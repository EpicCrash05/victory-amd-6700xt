//! The console's ray-tracing node test, `image_bvh_intersect_ray` and
//! `image_bvh64_intersect_ray`, as inline DXIL: the host has no instruction
//! that tests one ray against one node of the title's own structures.
//!
//! [`crate::bvh`] says what the instruction computes and is the reference:
//! the code made here does the same float operations in the same order
//! (DXIL float operations carry no fast-math flags, so the host may not
//! reorder or fuse them), and the tests in `intersect_tests.rs` run it on
//! the card against the reference.
//!
//! The title's nodes are in title memory, named by address: they are read
//! through the host's copies of title memory ([`Lower::memory`]), one look
//! in its directory per node (two for a 128-byte box node).
//!
//! Shape of the code, under the instruction's lane guard:
//!
//! ```text
//! kind = pointer & 7
//! box (4, 5):  4 child pointers; 24 box floats (kind 5) or 24 halves widened (kind 4);
//!              four slab tests; the sorting network
//! triangle (0-3): the id dword, three vertices at the bytes it names; the watertight test
//! other (6, 7): a triangle miss
//! ```
//!
//! Each lane reads only the dwords its node's kind needs: 28 for a 32-bit
//! box node, 16 for a 16-bit one, 10 for a triangle.

use super::{Attr, Bin, Fields, Inst, Lower, Operand, Reg, Term, V, Why, flags, pred};
use crate::bvh;
use crate::resource::BvhNodes;

#[cfg(test)]
thread_local! {
    /// The tests' stand-in for title memory ([`Lower::bvh_memory`]): a
    /// heap slot holding a raw buffer, and the title address of its first
    /// byte. (The card tests have no host to keep copies of title memory
    /// and their directory.)
    pub(in crate::emit) static TEST_MEMORY: std::cell::Cell<Option<(u32, u64)>> =
        const { std::cell::Cell::new(None) };
}

thread_local! {
    /// Set around [`Lower::memory`] for a node read under
    /// [`super::super::bvh_uniform`]: the handle is made from the first lane's slot.
    pub(in crate::emit) static UNIFORM_NEXT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Set around [`Lower::memory_view`] for a node read under
    /// [`super::super::bvh_fast`]; it leaves in `FAST_OUT` the first lane's
    /// handle and whether every lane of the wave has its copy.
    pub(in crate::emit) static FAST_NEXT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    pub(in crate::emit) static FAST_OUT: std::cell::Cell<Option<(V, V)>> = const { std::cell::Cell::new(None) };
}

/// Where the instruction's node is.
#[derive(Clone, Copy)]
enum NodeAt {
    /// At this byte of a raw buffer of the host.
    Buffer { handle: V, byte: V },
    /// In title memory: the raw view of the host copy holding the node's
    /// first 64 bytes and the node's byte in it ([`Lower::bvh_memory`]),
    /// the node's address, for the second half of a 128-byte node, and
    /// whether there is a copy; and the directory's entry for its page (the
    /// copy's number, the page's start in its view) when it was read here
    /// ([`super::super::bvh_half`]).
    Memory { handle: V, byte: V, low: V, high: V, mapped: V, entry: Option<(V, V)>, fast: Option<(V, V)> },
}

/// The shortcut's values in a node test ([`Lower::shortcut`]).
struct Short {
    /// The block it goes on in.
    at: usize,
    /// Box tests the emulated test answers (stage 4), and those the shortcut answers.
    emulated_box: V,
    answered_box: V,
    /// The first child of a box test the shortcut answers (the others are none).
    child: V,
    /// The stage after the query, and after a box test.
    stage: V,
    stage_after_box: V,
    root: V,
    instance: V,
    triangle: V,
}

/// The ray operands, as floats.
struct Ray {
    extent: V,
    origin: [V; 3],
    direction: [V; 3],
    inverse: [V; 3],
}

impl<'a> Lower<'a> {
    /// `image_bvh_intersect_ray` and `image_bvh64_intersect_ray`.
    pub(super) fn bvh(&mut self, inst: &Inst, b: usize, i: usize) -> Result<(), Why> {
        let Fields::Image {
            data,
            addr,
            rsrc,
            dmask,
            a16,
            d16,
            tfe,
            lwe,
            ..
        } = &inst.fields
        else {
            unreachable!()
        };
        if *a16 || *d16 || *tfe || *lwe || *dmask != 0xf {
            return Err("a ray-tracing node test with 16-bit operands or a partial result");
        }
        let wide = inst.name() == "image_bvh64_intersect_ray";
        // Operand VGPRs in order: the node pointer (two dwords in the
        // 64-bit form), the ray's extent, origin, direction and inverse
        // direction.
        let mut regs = Vec::new();
        for a in addr {
            if let Operand::Vector { reg, dwords } = *a {
                regs.extend((0..dwords).map(|k| reg + k));
            }
        }
        if regs.len() != if wide { 12 } else { 11 } {
            return Err("a ray-tracing node test's operands");
        }
        let Operand::Vector { reg: dst, .. } = *data else {
            return Err("a ray-tracing node test's result");
        };
        let site = (b, i);
        let nodes = self
            .x
            .res
            .bvh
            .iter()
            .find(|n| n.0 == site)
            .map(|n| n.1)
            .ok_or("an untracked ray-tracing structure")?;
        let (sort, barycentrics) = match nodes {
            BvhNodes::Resource => (true, true),
            BvhNodes::Memory { word1, word3 } => (
                word1 & bvh::BOX_SORT != 0,
                word3 & bvh::RETURN_BARYCENTRICS != 0,
            ),
        };
        if !barycentrics {
            // Mode 0 returns a triangle id and a hit status in the last two
            // dwords; no program of the title asks for it.
            return Err("a ray-tracing structure that returns triangle ids");
        }
        let guard = self.guard(b, i)?;
        let mut x = Vec::with_capacity(regs.len());
        for &r in &regs {
            let v = inst.read(Reg::V(r)).ok_or("an unread operand")?;
            x.push(self.i32_of(v)?);
        }
        let pointer = x[0];
        let pointer_high = wide.then(|| x[1]);
        let f: Vec<V> = x[1 + usize::from(wide)..]
            .iter()
            .map(|&v| self.as_float(v))
            .collect();
        let ray = Ray {
            extent: f[0],
            origin: [f[1], f[2], f[3]],
            direction: [f[4], f[5], f[6]],
            inverse: [f[7], f[8], f[9]],
        };
        // The walk's last page (`emit::bvh_page`): page + 1, copy, start.
        let hidden = super::super::bvh_page_regs(self.x.p.vgprs);
        let mut cache: Option<[V; 3]> = None;
        if let Some(h) = hidden {
            let mut kept = [pointer; 3];
            for (k, w) in kept.iter_mut().enumerate() {
                let v = inst.read(Reg::V(h + k as u8)).ok_or("an unread operand")?;
                *w = self.i32_of(v)?;
            }
            cache = Some(kept);
        }
        let mut kept_after = cache;
        // The shortcut (`emit::hwrt_shortcut`): stage, root, instance, triangle.
        let shortcut_regs = super::super::bvh_hidden_regs(self.x.p.vgprs).filter(|&(_, n)| n == 4 && super::super::hwrt_shortcut());
        let mut walk: Option<[V; 4]> = None;
        if let Some((h, _)) = shortcut_regs {
            let mut w = [pointer; 4];
            for (k, x) in w.iter_mut().enumerate() {
                let v = inst.read(Reg::V(h + k as u8)).ok_or("an unread operand")?;
                *x = self.i32_of(v)?;
            }
            walk = Some(w);
        }
        let c = self.cur;
        let at = match nodes {
            BvhNodes::Resource => {
                let src = self
                    .descriptors
                    .get(&(site, false))
                    .copied()
                    .ok_or("an untracked ray-tracing structure")?;
                let handle = self.handle(site, src, false, (11, 0))?;
                // (pointer >> 3) << 6 from the buffer's start.
                let (kind_bits, k3) = (self.s.m.i32(!7), self.s.m.i32(3));
                let byte = self.s.m.bin(c, Bin::And, pointer, kind_bits);
                let byte = self.s.m.bin(c, Bin::Shl, byte, k3);
                NodeAt::Buffer { handle, byte }
            }
            BvhNodes::Memory { .. } => {
                let Operand::Scalar { code, .. } = *rsrc else {
                    return Err("a ray-tracing structure descriptor not in SGPRs");
                };
                let mut words = [pointer; 2];
                for (k, w) in words.iter_mut().enumerate() {
                    let v = inst
                        .read(Reg::S(code + k as u8))
                        .ok_or("an unread operand")?;
                    *w = self.i32_of(v)?;
                }
                let (low, high) = self.bvh_address(words[0], words[1], pointer, pointer_high);
                // One look for the node's copy, before the branches: a
                // node is 64 bytes on 64, so its first half lies in one
                // 64 KiB page whatever its kind.
                Self::fast_begin();
                let (handle, byte, mapped, entry) = match cache {
                    Some(kept) => {
                        let (handle, byte, mapped, after) = self.bvh_memory_kept(low, high, guard, kept);
                        kept_after = Some(after);
                        (handle, byte, mapped, None)
                    }
                    None => self.bvh_memory(low, high, guard),
                };
                let fast = Self::fast_end();
                NodeAt::Memory {
                    handle,
                    byte,
                    low,
                    high,
                    mapped,
                    entry,
                    fast,
                }
            }
        };
        let zero = self.s.m.i32(0);
        let gate = self.begin_guarded(guard);
        let head = self.cur;
        let (k4, k6, k7) = (self.s.m.i32(4), self.s.m.i32(6), self.s.m.i32(7));
        let kind = self.s.m.bin(head, Bin::And, pointer, k7);
        let pair = self.s.m.bin(head, Bin::And, pointer, k6);
        let is_box = self.s.m.cmp(head, pred::EQ, pair, k4);
        let is_triangle = self.s.m.cmp(head, pred::IULT, kind, k4);
        let (box_block, leaf_block) = (self.s.m.new_block(), self.s.m.new_block());
        let (triangle_block, join) = (self.s.m.new_block(), self.s.m.new_block());
        let short = match walk {
            Some(w) => Some(self.shortcut(head, w, pointer, is_box, &ray)),
            None => None,
        };
        let (branch_from, emulated_box) = match &short {
            Some(s) => (s.at, s.emulated_box),
            None => (head, is_box),
        };
        self.s
            .m
            .terminate(branch_from, Term::CondBr(emulated_box, box_block, leaf_block));
        self.s
            .m
            .terminate(leaf_block, Term::CondBr(is_triangle, triangle_block, join));
        self.cur = box_block;
        let boxes = self.bvh_boxes(at, kind, &ray, sort);
        let box_end = self.cur;
        self.s.m.terminate(box_end, Term::Br(join));
        self.cur = triangle_block;
        let triangle = self.bvh_triangle(at, kind, &ray);
        let triangle_end = self.cur;
        self.s.m.terminate(triangle_end, Term::Br(join));
        self.cur = join;
        // Kinds 6 and 7 (an instance, a procedural primitive): not known
        // what the console returns; the title's programs do not read it.
        let other = bvh::MISS.map(|f| self.s.m.i32(f.to_bits()));
        let i32t = self.s.t.i32;
        let mut results = Vec::with_capacity(4);
        for k in 0..4 {
            let phi = self.s.m.phi(join, i32t);
            self.s.m.set_phi(
                phi,
                vec![
                    (boxes[k], box_end),
                    (triangle[k], triangle_end),
                    (other[k], leaf_block),
                ],
            );
            results.push((phi, zero));
        }
        let mut stage_after = None;
        if let Some(s) = &short {
            let none = self.s.m.i32(bvh::NONE);
            for (k, r) in results.iter_mut().enumerate() {
                let ours = if k == 0 { s.child } else { none };
                r.0 = self.s.m.select(join, s.answered_box, ours, r.0);
            }
            // After a triangle test in the bottom level the walk is done.
            let (two, three) = (self.s.m.i32(2), self.s.m.i32(3));
            let in_bottom = self.s.m.cmp(join, pred::EQ, s.stage, two);
            let tri_done = self.s.m.bin(join, Bin::And, is_triangle, in_bottom);
            let stage = self.s.m.select(join, tri_done, three, s.stage_after_box);
            results.push((stage, zero));
            results.push((s.root, zero));
            results.push((s.instance, zero));
            results.push((s.triangle, zero));
            stage_after = Some(());
        }
        let results = self.end_guarded(gate, &results);
        for (k, &r) in results.iter().take(4).enumerate() {
            self.write(inst, Reg::V(dst + k as u8), r, guard);
        }
        if let (Some((h, _)), Some(())) = (shortcut_regs, stage_after) {
            for (k, &v) in results[4..8].iter().enumerate() {
                self.write(inst, Reg::V(h + k as u8), v, guard);
            }
        }
        if let (Some(h), Some(after)) = (hidden, kept_after) {
            for (k, &v) in after.iter().enumerate() {
                self.write(inst, Reg::V(h + k as u8), v, guard);
            }
        }
        Ok(())
    }

    /// Around a node's look in title memory: under [`super::super::bvh_fast`]
    /// `Lower::memory_view` also makes the first lane's handle.
    fn fast_begin() {
        FAST_OUT.set(None);
        FAST_NEXT.set(super::super::bvh_fast());
    }

    fn fast_end() -> Option<(V, V)> {
        FAST_NEXT.set(false);
        FAST_OUT.take()
    }

    /// The shortcut's part of a node test (`emit::hwrt_shortcut`), in `head` (it goes on in another block,
    /// [`Short::at`]): a new walk's first box test traces the ray against the mirror's top level.
    ///
    /// `w`: the walk's stage (0 none yet, 1 at the top level's hit, 2 in its bottom level, 3 done, 4 the
    /// emulated walk: no mirror for this dispatch), the pointer of its first node, and the hit's instance and
    /// triangle node pointers (relative to their structures, as the nodes hold them).
    fn shortcut(&mut self, head: usize, w: [V; 4], pointer: V, is_box: V, ray: &Ray) -> Short {
        use super::super::shader::{SLOT_TLAS, SLOT_TLAS_INFO, flags};
        let [stage, root, instance, triangle] = w;
        let k = |l: &mut Self, v: u32| l.s.m.i32(v);
        let (zero, one, three, four) = (k(self, 0), k(self, 1), k(self, 3), k(self, 4));
        let none = k(self, bvh::NONE);
        // A new walk: a box test before any, or the first node of a walk that is done again.
        let fresh = self.s.m.cmp(head, pred::EQ, stage, zero);
        let done = self.s.m.cmp(head, pred::EQ, stage, three);
        let again = self.s.m.cmp(head, pred::EQ, pointer, root);
        let again = self.s.m.bin(head, Bin::And, done, again);
        let new = self.s.m.bin(head, Bin::Or, fresh, again);
        let new = self.s.m.bin(head, Bin::And, new, is_box);
        let i32t = self.s.t.i32;
        let (f32t, i1t, void) = (self.s.t.f32, self.s.t.i1, self.s.t.void);
        let no_query = super::super::hwrt_no_query();
        let tlas = if no_query >= 2 { zero } else { self.s.root_as_handle(SLOT_TLAS) };
        let info = self.s.root_srv_handle(SLOT_TLAS_INFO);
        // Whether there is a mirror, read before any trace: with none (or a ray a trace may not take: an
        // extent not in (0, 1e30), a direction or origin with a NaN) the walk is emulated (stage 4).
        let words = {
            let (iu, mask, align) = (self.s.m.undef(i32t), self.s.m.i8(0b1001), k(self, 4));
            let r = self.s.op(head, "rawBufferLoad.f32", Attr::ReadOnly, self.s.t.res_ret, 139, &[info, zero, iu, mask, align]);
            [0u32, 3].map(|n| {
                let f = self.s.m.extract(head, r, n);
                let save = self.cur;
                self.cur = head;
                let v = self.as_int(f);
                self.cur = save;
                v
            })
        };
        let there = self.s.m.cmp(head, pred::NE, words[0], zero);
        let records = words[1];
        let (fzero, fbig) = (self.s.m.f32(0), self.s.m.f32(1.0e30f32.to_bits()));
        let mut valid = self.s.m.cmp(head, pred::OGT, ray.extent, fzero);
        let below = self.s.m.cmp(head, pred::OLT, ray.extent, fbig);
        valid = self.s.m.bin(head, Bin::And, valid, below);
        for &c in ray.origin.iter().chain(ray.direction.iter()) {
            let ordered = self.s.m.cmp(head, pred::ORD, c, c);
            valid = self.s.m.bin(head, Bin::And, valid, ordered);
        }
        let go = self.s.m.bin(head, Bin::And, there, valid);
        let go = self.s.m.bin(head, Bin::And, go, new);
        let four_h = k(self, 4);
        let skipped_stage = self.s.m.select(head, new, four_h, stage);
        let (query, after) = (self.s.m.new_block(), self.s.m.new_block());
        self.s.m.terminate(head, Term::CondBr(go, query, after));
        // The ray query.
        self.cur = query;
        let q = query;
        // (1: force opaque; the mirror's geometry is opaque anyway: one Proceed completes the walk)
        // Allocated in the entry block, as dxc does: never inside the walk's loop.
        let (status, id, prim) = if no_query >= 1 {
            (zero, zero, zero)
        } else {
            let rq = match self.s.ray_query {
                Some(rq) => rq,
                None => {
                    let entry = self.s.entry;
                    // (constant flags 0, as dxc allocates them; opaque is asked for at the trace)
                    let rq = self.s.op(entry, "allocateRayQuery", Attr::NoUnwind, i32t, 178, &[zero]);
                    self.s.ray_query = Some(rq);
                    rq
                }
            };
            let mask = k(self, 0xFF);
            let mut args = vec![rq, tlas, one, mask];
            args.extend(ray.origin);
            args.push(fzero);
            args.extend(ray.direction);
            args.push(ray.extent);
            self.s.op(q, "rayQuery_TraceRayInline", Attr::NoUnwind, void, 179, &args);
            self.s.op(q, "rayQuery_Proceed.i1", Attr::NoUnwind, i1t, 180, &[rq]);
            let status = self.s.op(q, "rayQuery_StateScalar.i32", Attr::ReadOnly, i32t, 184, &[rq]);
            let id = self.s.op(q, "rayQuery_StateScalar.i32", Attr::ReadOnly, i32t, 208, &[rq]);
            let prim = self.s.op(q, "rayQuery_StateScalar.i32", Attr::ReadOnly, i32t, 210, &[rq]);
            self.s.flags |= flags::RAYTRACING_TIER_1_1;
            (status, id, prim)
        };
        let _ = f32t;
        // (1: a committed triangle hit)
        let hit = self.s.m.cmp(q, pred::EQ, status, one);
        // InstanceID: the record's index (13 bits) and the bottom level's triangle nodes' offset / 64 above it.
        let (low13, k13, k64, k128, k3, k6) = (k(self, 0x1FFF), k(self, 13), k(self, 64), k(self, 128), k(self, 3), k(self, 6));
        let index = self.s.m.bin(q, Bin::And, id, low13);
        let first = self.s.m.bin(q, Bin::LShr, id, k13);
        let first = self.s.m.bin(q, Bin::Mul, first, k64);
        let rec = self.s.m.bin(q, Bin::Mul, index, k128);
        let rec = self.s.m.bin(q, Bin::Add, records, rec);
        let rec = self.s.m.bin(q, Bin::LShr, rec, k3);
        let inst_ptr = self.s.m.bin(q, Bin::Or, rec, k6);
        let tri = self.s.m.bin(q, Bin::Mul, prim, k64);
        let tri = self.s.m.bin(q, Bin::Add, first, tri);
        let tri_ptr = self.s.m.bin(q, Bin::LShr, tri, k3);
        // A hit: stage 1; a miss: done (no mirror: stage 4, from the head).
        let on_hit = if super::super::hwrt_miss_only() { four } else { one };
        let new_stage = self.s.m.select(q, hit, on_hit, three);
        let query_end = self.cur;
        self.s.m.terminate(query_end, Term::Br(after));
        self.cur = after;
        let a = after;
        let phi = |l: &mut Self, ours: V, theirs: V| {
            let p = l.s.m.phi(a, i32t);
            l.s.m.set_phi(p, vec![(ours, query_end), (theirs, head)]);
            p
        };
        let stage1 = phi(self, new_stage, skipped_stage);
        let instance1 = phi(self, inst_ptr, instance);
        let triangle1 = phi(self, tri_ptr, triangle);
        let new_phi = {
            let p = self.s.m.phi(a, i1t);
            let t = self.s.m.bool(true);
            self.s.m.set_phi(p, vec![(t, query_end), (new, head)]);
            p
        };
        let root1 = self.s.m.select(a, new_phi, pointer, root);
        // Box tests: emulated only in stage 4; the others answered here.
        let emulating = self.s.m.cmp(a, pred::EQ, stage1, four);
        let emulated_box = self.s.m.bin(a, Bin::And, is_box, emulating);
        let on = self.s.m.bool(true);
        let not_emulating = self.s.m.bin(a, Bin::Xor, emulating, on);
        let answered_box = self.s.m.bin(a, Bin::And, is_box, not_emulating);
        let at_hit = self.s.m.cmp(a, pred::EQ, stage1, one);
        // A new walk's first box test: the instance (or nothing); stage 1's next box test (the bottom level's
        // root): the triangle, and stage 2.
        let child_new = self.s.m.select(a, at_hit, instance1, none);
        let child_next = self.s.m.select(a, at_hit, triangle1, none);
        let child = self.s.m.select(a, new_phi, child_new, child_next);
        let two = k(self, 2);
        let not_new = self.s.m.bin(a, Bin::Xor, new_phi, on);
        let into_bottom = self.s.m.bin(a, Bin::And, answered_box, not_new);
        let into_bottom = self.s.m.bin(a, Bin::And, into_bottom, at_hit);
        let stage_after_box = self.s.m.select(a, into_bottom, two, stage1);
        Short { at: a, emulated_box, answered_box, child, stage: stage1, stage_after_box, root: root1, instance: instance1, triangle: triangle1 }
    }

    /// [`Self::bvh_memory`] with the walk's last page `kept` (page + 1, the
    /// copy's number, its start; page + 1 is 0 for none): a node in that page
    /// takes its copy from there, any other has the directory read. Also the
    /// page to keep after it (none where the page has no copy). Goes on in
    /// another block.
    fn bvh_memory_kept(&mut self, low: V, high: V, guard: Option<V>, kept: [V; 3]) -> (V, V, V, [V; 3]) {
        use super::super::shader::MEMORY_READ_ONLY;
        let page = self.memory_page(low, high);
        let head = self.cur;
        let one = self.s.m.i32(1);
        let page1 = self.s.m.bin(head, Bin::Add, page, one);
        let hit = self.s.m.cmp(head, pred::EQ, page1, kept[0]);
        let (miss, join) = (self.s.m.new_block(), self.s.m.new_block());
        self.s.m.terminate(head, Term::CondBr(hit, join, miss));
        self.cur = miss;
        let (number_m, start_m) = self.memory_entry(page, guard);
        let miss_end = self.cur;
        self.s.m.terminate(miss_end, Term::Br(join));
        self.cur = join;
        let i32t = self.s.t.i32;
        let number = self.s.m.phi(join, i32t);
        self.s.m.set_phi(number, vec![(kept[1], head), (number_m, miss_end)]);
        let start = self.s.m.phi(join, i32t);
        self.s.m.set_phi(start, vec![(kept[2], head), (start_m, miss_end)]);
        let (mask, zero) = (self.s.m.i32(!MEMORY_READ_ONLY), self.s.m.i32(0));
        let copy = self.s.m.bin(join, Bin::And, number, mask);
        let there = self.s.m.cmp(join, pred::NE, copy, zero);
        self.page_there = Some(there);
        let page1 = self.s.m.select(join, there, page1, zero);
        UNIFORM_NEXT.set(super::super::bvh_uniform());
        let (handle, byte) = self.memory_view(number, start, low, false);
        UNIFORM_NEXT.set(false);
        (handle, byte, there, [page1, number, start])
    }

    /// Title memory at `low`/`high` for a node's bytes: the raw view of the
    /// host copy holding the address and the byte in that view
    /// ([`Lower::memory`]: a page the host has no copy of reads zeros and
    /// is left for the host to fetch, for lanes that run).
    fn bvh_memory(&mut self, low: V, high: V, guard: Option<V>) -> (V, V, V, Option<(V, V)>) {
        #[cfg(test)]
        if let Some((slot, base)) = TEST_MEMORY.get() {
            // The buffer at heap slot `slot` holds the bytes from title
            // address `base` on; any other address reads past its end,
            // which is zeros.
            let c = self.cur;
            let slot = self.s.m.i32(slot);
            let handle = self.s.heap_handle(c, slot, false, false, (11, 0));
            let (base_low, base_high) =
                (self.s.m.i32(base as u32), self.s.m.i32((base >> 32) as u32));
            let at = self.s.m.bin(c, Bin::Sub, low, base_low);
            let in_low = self.s.m.cmp(c, pred::IUGE, low, base_low);
            let in_high = self.s.m.cmp(c, pred::EQ, high, base_high);
            let inside = self.s.m.bin(c, Bin::And, in_low, in_high);
            let outside = self.s.m.i32(0xffff_ff00);
            let at = self.s.m.select(c, inside, at, outside);
            return (handle, at, inside, None);
        }
        if super::super::bvh_half() {
            // (`Lower::memory` in its parts, to keep the entry for the node's
            // second half)
            let page = self.memory_page(low, high);
            let (number, start) = self.memory_entry(page, guard);
            let mapped = self.page_there.expect("memory says");
            UNIFORM_NEXT.set(super::super::bvh_uniform());
            let (handle, byte) = self.memory_view(number, start, low, false);
            UNIFORM_NEXT.set(false);
            return (handle, byte, mapped, Some((number, start)));
        }
        UNIFORM_NEXT.set(super::super::bvh_uniform());
        let (handle, byte) = self.memory(low, high, guard, false);
        UNIFORM_NEXT.set(false);
        let mapped = self.page_there.expect("memory says");
        (handle, byte, mapped, None)
    }

    /// The second 64 bytes of a 128-byte node: in a page, and in a copy, of
    /// their own maybe. Goes on in another block.
    fn bvh_second_half(&mut self, at: NodeAt) -> NodeAt {
        match at {
            NodeAt::Buffer { handle, byte } => {
                let size = self.s.m.i32(64);
                let byte = self.s.m.bin(self.cur, Bin::Add, byte, size);
                NodeAt::Buffer { handle, byte }
            }
            NodeAt::Memory {
                low,
                high,
                mapped,
                entry: Some((number, start)),
                ..
            } => {
                // The first half's page holds the second too, but where the
                // node starts in the page's last 64 bytes: only there is the
                // directory read again (`emit::bvh_half`).
                let (low2, high2) = self.address_plus(low, high, 64);
                let head = self.cur;
                let tail = self.s.m.i32(0xFFC0);
                let at_end = self.s.m.bin(head, Bin::And, low, tail);
                let crosses = self.s.m.cmp(head, pred::EQ, at_end, tail);
                let (far, join) = (self.s.m.new_block(), self.s.m.new_block());
                self.s.m.terminate(head, Term::CondBr(crosses, far, join));
                self.cur = far;
                let page = self.memory_page(low2, high2);
                // Every lane in this block runs the instruction.
                let (number2, start2) = self.memory_entry(page, None);
                let mapped2 = self.page_there.expect("memory says");
                let far_end = self.cur;
                self.s.m.terminate(far_end, Term::Br(join));
                self.cur = join;
                let i32t = self.s.t.i32;
                let number = {
                    let phi = self.s.m.phi(join, i32t);
                    self.s.m.set_phi(phi, vec![(number, head), (number2, far_end)]);
                    phi
                };
                let start = {
                    let phi = self.s.m.phi(join, i32t);
                    self.s.m.set_phi(phi, vec![(start, head), (start2, far_end)]);
                    phi
                };
                let i1t = self.s.m.type_of(mapped);
                let mapped = {
                    let phi = self.s.m.phi(join, i1t);
                    self.s.m.set_phi(phi, vec![(mapped, head), (mapped2, far_end)]);
                    phi
                };
                self.page_there = Some(mapped);
                Self::fast_begin();
                let (handle, byte) = self.memory_view(number, start, low2, false);
                let fast = Self::fast_end();
                NodeAt::Memory {
                    handle,
                    byte,
                    low: low2,
                    high: high2,
                    mapped,
                    entry: Some((number, start)),
                    fast,
                }
            }
            NodeAt::Memory { low, high, .. } => {
                let (low, high) = self.address_plus(low, high, 64);
                // Every lane in this block runs the instruction.
                Self::fast_begin();
                let (handle, byte, mapped, entry) = self.bvh_memory(low, high, None);
                let fast = Self::fast_end();
                NodeAt::Memory {
                    handle,
                    byte,
                    low,
                    high,
                    mapped,
                    entry,
                    fast,
                }
            }
        }
    }

    /// `count` dwords of 64 bytes of a node from their byte `base` + `offset`
    /// (`base` computed, `offset` fixed), read four at a time.
    fn bvh_node_words(&mut self, at: NodeAt, base: Option<V>, offset: u32, count: u32) -> Vec<V> {
        if let NodeAt::Memory { handle, byte, fast: Some((uniform, all)), .. } = at {
            // Every lane's copy the first lane's: the loads through its handle
            // (no loop over copies); otherwise through each lane's own.
            let head = self.cur;
            let (one, many, join) = (self.s.m.new_block(), self.s.m.new_block(), self.s.m.new_block());
            self.s.m.terminate(head, Term::CondBr(all, one, many));
            self.cur = one;
            let a = self.bvh_node_loads(uniform, byte, base, offset, count);
            let one_end = self.cur;
            self.s.m.terminate(one_end, Term::Br(join));
            self.cur = many;
            let b = self.bvh_node_loads(handle, byte, base, offset, count);
            let many_end = self.cur;
            self.s.m.terminate(many_end, Term::Br(join));
            self.cur = join;
            let i32t = self.s.t.i32;
            return a
                .into_iter()
                .zip(b)
                .map(|(x, y)| {
                    let phi = self.s.m.phi(join, i32t);
                    self.s.m.set_phi(phi, vec![(x, one_end), (y, many_end)]);
                    phi
                })
                .collect();
        }
        let (handle, start_byte) = match at {
            NodeAt::Buffer { handle, byte } | NodeAt::Memory { handle, byte, .. } => (handle, byte),
        };
        self.bvh_node_loads(handle, start_byte, base, offset, count)
    }

    /// [`Self::bvh_node_words`] through `handle`, in the current block.
    fn bvh_node_loads(&mut self, handle: V, start_byte: V, base: Option<V>, offset: u32, count: u32) -> Vec<V> {
        let (undef, align) = (self.s.m.undef(self.s.t.i32), self.s.m.i32(4));
        let mut out = Vec::with_capacity(count as usize);
        for start in (0..count).step_by(4) {
            let n = (count - start).min(4);
            let node_byte = offset + 4 * start;
            let mut byte = start_byte;
            let c = self.cur;
            if let Some(b) = base {
                byte = self.s.m.bin(c, Bin::Add, byte, b);
            }
            let k = self.s.m.i32(node_byte);
            let byte = self.s.m.bin(c, Bin::Add, byte, k);
            let mask = self.s.m.i8((1u8 << n) - 1);
            let r = self.s.op(
                c,
                "rawBufferLoad.f32",
                Attr::ReadOnly,
                self.s.t.res_ret,
                139,
                &[handle, byte, undef, mask, align],
            );
            for k in 0..n {
                let f = self.s.m.extract(c, r, k);
                out.push(self.as_int(f));
            }
        }
        out
    }

    /// The node's title address, [`bvh::node_address`]: the descriptor's
    /// base (dword 0 and the low byte of dword 1, in 256-byte units) plus
    /// `(pointer >> 3) << 6`.
    fn bvh_address(&mut self, word0: V, word1: V, pointer: V, pointer_high: Option<V>) -> (V, V) {
        let c = self.cur;
        let i64t = self.s.m.int(64);
        let (zero, byte) = (self.s.m.i32(0), self.s.m.i32(0xff));
        let base_high = self.s.m.bin(c, Bin::And, word1, byte);
        let base = self.join64(word0, base_high);
        let k8 = self.s.m.int_const(i64t, 8);
        let base = self.s.m.bin(c, Bin::Shl, base, k8);
        let p = self.join64(pointer, pointer_high.unwrap_or(zero));
        let (k3, k6) = (self.s.m.int_const(i64t, 3), self.s.m.int_const(i64t, 6));
        let p = self.s.m.bin(c, Bin::LShr, p, k3);
        let p = self.s.m.bin(c, Bin::Shl, p, k6);
        let a = self.s.m.bin(c, Bin::Add, base, p);
        self.s.flags |= flags::INT64;
        self.split64(a)
    }

    /// The box test ([`bvh::boxes`]): four result dwords. Starts in the
    /// current block and leaves `self.cur` at the block it ends in.
    fn bvh_boxes(&mut self, at: NodeAt, kind: V, ray: &Ray, sort: bool) -> [V; 4] {
        let children = self.bvh_node_words(at, None, 0, 4);
        // (the read may end in another block: `emit::bvh_fast`)
        let head = self.cur;
        let k5 = self.s.m.i32(5);
        let wide = self.s.m.cmp(head, pred::EQ, kind, k5);
        let (wide_block, half_block) = (self.s.m.new_block(), self.s.m.new_block());
        let join = self.s.m.new_block();
        self.s
            .m
            .terminate(head, Term::CondBr(wide, wide_block, half_block));
        // 32-bit floats: 24 dwords from byte 16.
        self.cur = wide_block;
        let k16 = self.s.m.i32(16);
        let mut words = self.bvh_node_words(at, None, 16, 12);
        let second = self.bvh_second_half(at);
        words.extend(self.bvh_node_words(second, None, 0, 12));
        let floats: Vec<V> = words.iter().map(|&w| self.as_float(w)).collect();
        // (The look for the second half goes on in another block.)
        let wide_block = self.cur;
        self.s.m.terminate(wide_block, Term::Br(join));
        // 16-bit floats: 24 halves in 12 dwords from byte 16, the low half
        // of a dword first.
        self.cur = half_block;
        let words = self.bvh_node_words(at, None, 16, 12);
        let half_block = self.cur;
        let f32t = self.s.t.f32;
        let mut halves = Vec::with_capacity(24);
        for n in 0..24 {
            let mut h = words[n / 2];
            if n % 2 == 1 {
                h = self.s.m.bin(half_block, Bin::LShr, h, k16);
            }
            // The conversion reads the low 16 bits.
            halves.push(self.s.op(
                half_block,
                "legacyF16ToF32",
                Attr::ReadNone,
                f32t,
                131,
                &[h],
            ));
        }
        self.s.m.terminate(half_block, Term::Br(join));
        self.cur = join;
        // A page that is not there reads zeros, which are a child and a box:
        // no child of it is hit. (The last two boxes of a 128-byte node are in
        // its second half.)
        let there = match (at, second) {
            (NodeAt::Memory { mapped: first, .. }, NodeAt::Memory { mapped: last, .. }) => {
                let i1t = self.s.m.type_of(first);
                let mapped = self.s.m.phi(join, i1t);
                self.s
                    .m
                    .set_phi(mapped, vec![(last, wide_block), (first, half_block)]);
                let both = self.s.m.bin(join, Bin::And, first, mapped);
                Some([first, first, both, both])
            }
            _ => None,
        };
        let mut coords = Vec::with_capacity(24);
        for n in 0..24 {
            let phi = self.s.m.phi(join, f32t);
            self.s
                .m
                .set_phi(phi, vec![(floats[n], wide_block), (halves[n], half_block)]);
            coords.push(phi);
        }
        // The inverse direction held finite ([`bvh::boxes`]).
        let (most, least) = (
            self.s.m.f32(f32::MAX.to_bits()),
            self.s.m.f32((-f32::MAX).to_bits()),
        );
        let inverse = ray.inverse.map(|x| {
            let x = self.binary(35, x, least);
            self.binary(36, x, most)
        });
        let c = join;
        let (none, infinity, fzero) = (
            self.s.m.i32(bvh::NONE),
            self.s.m.f32(f32::INFINITY.to_bits()),
            self.s.m.f32(0),
        );
        let mut ids = [none; 4];
        let mut distances = [infinity; 4];
        for n in 0..4 {
            let bx = &coords[6 * n..6 * n + 6];
            let (mut near, mut far) = ([fzero; 3], [fzero; 3]);
            for a in 0..3 {
                let low = self.s.m.bin(c, Bin::Sub, bx[a], ray.origin[a]);
                let low = self.s.m.bin(c, Bin::Mul, low, inverse[a]);
                let high = self.s.m.bin(c, Bin::Sub, bx[3 + a], ray.origin[a]);
                let high = self.s.m.bin(c, Bin::Mul, high, inverse[a]);
                near[a] = self.binary(36, low, high);
                far[a] = self.binary(35, low, high);
            }
            let enter = self.binary(35, near[0], near[1]);
            let enter = self.binary(35, enter, near[2]);
            let leave = self.binary(36, far[0], far[1]);
            let leave = self.binary(36, leave, far[2]);
            let from = self.binary(35, enter, fzero);
            // Ordered compares: a NaN anywhere is a miss.
            let through = self.s.m.cmp(c, pred::OGE, leave, from);
            let before = self.s.m.cmp(c, pred::OLT, enter, ray.extent);
            let off = self.is_nan_f32(bx[0]);
            let on = self.s.m.bool(true);
            let on = self.s.m.bin(c, Bin::Xor, off, on);
            let hit = self.s.m.bin(c, Bin::And, through, before);
            let hit = self.s.m.bin(c, Bin::And, hit, on);
            let child = self.s.m.cmp(c, pred::NE, children[n], none);
            let hit = self.s.m.bin(c, Bin::And, hit, child);
            let hit = match there {
                Some(there) => self.s.m.bin(c, Bin::And, hit, there[n]),
                None => hit,
            };
            ids[n] = self.s.m.select(c, hit, children[n], none);
            distances[n] = self.s.m.select(c, hit, enter, infinity);
        }
        if sort {
            for (a, b) in [(0, 1), (2, 3), (0, 2), (1, 3), (1, 2)] {
                let swap = self.s.m.cmp(c, pred::OLT, distances[b], distances[a]);
                let (da, db) = (distances[a], distances[b]);
                distances[a] = self.s.m.select(c, swap, db, da);
                distances[b] = self.s.m.select(c, swap, da, db);
                let (ia, ib) = (ids[a], ids[b]);
                ids[a] = self.s.m.select(c, swap, ib, ia);
                ids[b] = self.s.m.select(c, swap, ia, ib);
            }
        }
        ids
    }

    /// The triangle test ([`bvh::triangle`] of [`bvh::triangle_vertices`]):
    /// four result dwords, made in the current block.
    fn bvh_triangle(&mut self, at: NodeAt, kind: V, ray: &Ray) -> [V; 4] {
        let k = |l: &mut Self, v: u32| l.s.m.i32(v);
        // The triangle's byte of the dword at byte 60: which of its
        // vertices barycentric I and J weigh.
        let id = self.bvh_node_words(at, None, 60, 1)[0];
        // (each read may end in another block: `emit::bvh_fast`)
        let mut c = self.cur;
        let (k2, k3, k12, k15) = (k(self, 2), k(self, 3), k(self, 12), k(self, 15));
        let shift = self.s.m.bin(c, Bin::Shl, kind, k3);
        let id = self.s.m.bin(c, Bin::LShr, id, shift);
        let i = self.s.m.bin(c, Bin::And, id, k3);
        let j = self.s.m.bin(c, Bin::LShr, id, k2);
        let j = self.s.m.bin(c, Bin::And, j, k3);
        let first = self.s.m.bin(c, Bin::Sub, k3, i);
        let first = self.s.m.bin(c, Bin::Sub, first, j);
        let first = self.s.m.bin(c, Bin::And, first, k3);
        // The node's vertices the triangle is made of, four bits each.
        let (k0, k1) = (k(self, 0), k(self, 1));
        let maps: [V; 4] = std::array::from_fn(|n| k(self, bvh::vertex_map(n as u32)));
        let (is0, is1, is2) = (
            self.s.m.cmp(c, pred::EQ, kind, k0),
            self.s.m.cmp(c, pred::EQ, kind, k1),
            self.s.m.cmp(c, pred::EQ, kind, k2),
        );
        let map = self.s.m.select(c, is2, maps[2], maps[3]);
        let map = self.s.m.select(c, is1, maps[1], map);
        let map = self.s.m.select(c, is0, maps[0], map);
        let mut p = Vec::with_capacity(3);
        for n in [first, i, j] {
            let nibble = self.s.m.bin(c, Bin::Shl, n, k2);
            let vertex = self.s.m.bin(c, Bin::LShr, map, nibble);
            let vertex = self.s.m.bin(c, Bin::And, vertex, k15);
            let byte = self.s.m.bin(c, Bin::Mul, vertex, k12);
            let words = self.bvh_node_words(at, Some(byte), 0, 3);
            c = self.cur;
            // Relative to the ray's origin.
            let r: Vec<V> = (0..3)
                .map(|a| {
                    let f = self.as_float(words[a]);
                    self.s.m.bin(c, Bin::Sub, f, ray.origin[a])
                })
                .collect();
            p.push([r[0], r[1], r[2]]);
        }
        // The ray's largest axis z, and x and y after it in an order that
        // keeps the winding.
        let fzero = self.s.m.f32(0);
        let size = ray.direction.map(|d| self.unary(6, d));
        let xy = self.s.m.cmp(c, pred::OGE, size[0], size[1]);
        let xz = self.s.m.cmp(c, pred::OGE, size[0], size[2]);
        let yz = self.s.m.cmp(c, pred::OGE, size[1], size[2]);
        let z0 = self.s.m.bin(c, Bin::And, xy, xz);
        let on = self.s.m.bool(true);
        let not_xy = self.s.m.bin(c, Bin::Xor, xy, on);
        let z1 = self.s.m.bin(c, Bin::And, not_xy, yz);
        // Component (kz + n) % 3 of `q`.
        let pick = |l: &mut Self, q: [V; 3], n: usize| {
            let rest = l.s.m.select(c, z1, q[(1 + n) % 3], q[(2 + n) % 3]);
            l.s.m.select(c, z0, q[n % 3], rest)
        };
        let dz = pick(self, ray.direction, 0);
        let backwards = self.s.m.cmp(c, pred::OLT, dz, fzero);
        // (x, y, z) of `q`: the two after the largest axis, swapped for a
        // ray that runs backwards along it.
        let axes = |l: &mut Self, q: [V; 3]| {
            let (x, y) = (pick(l, q, 1), pick(l, q, 2));
            [
                l.s.m.select(c, backwards, y, x),
                l.s.m.select(c, backwards, x, y),
                pick(l, q, 0),
            ]
        };
        let d = axes(self, ray.direction);
        let sz = pick(self, ray.inverse, 0);
        let sx = self.s.m.bin(c, Bin::Mul, d[0], sz);
        let sy = self.s.m.bin(c, Bin::Mul, d[1], sz);
        let mut sheared = Vec::with_capacity(3);
        for r in p {
            let r = axes(self, r);
            let x = self.s.m.bin(c, Bin::Mul, sx, r[2]);
            let x = self.s.m.bin(c, Bin::Sub, r[0], x);
            let y = self.s.m.bin(c, Bin::Mul, sy, r[2]);
            let y = self.s.m.bin(c, Bin::Sub, r[1], y);
            let z = self.s.m.bin(c, Bin::Mul, sz, r[2]);
            sheared.push((x, y, z));
        }
        let [(ax, ay, az), (bx, by, bz), (cx, cy, cz)] = sheared[..] else {
            unreachable!()
        };
        // p * q - r * s.
        let cross = |l: &mut Self, p: V, q: V, r: V, s: V| {
            let a = l.s.m.bin(c, Bin::Mul, p, q);
            let b = l.s.m.bin(c, Bin::Mul, r, s);
            l.s.m.bin(c, Bin::Sub, a, b)
        };
        let u = cross(self, cx, by, cy, bx);
        let v = cross(self, ax, cy, ay, cx);
        let w = cross(self, bx, ay, by, ax);
        let any = |l: &mut Self, p: u8| {
            let a = l.s.m.cmp(c, p, u, fzero);
            let b = l.s.m.cmp(c, p, v, fzero);
            let d = l.s.m.cmp(c, p, w, fzero);
            let a = l.s.m.bin(c, Bin::Or, a, b);
            l.s.m.bin(c, Bin::Or, a, d)
        };
        let behind = any(self, pred::OLT);
        let before = any(self, pred::OGT);
        let outside = self.s.m.bin(c, Bin::And, behind, before);
        let inside = self.s.m.bin(c, Bin::Xor, outside, on);
        let det = self.s.m.bin(c, Bin::Add, v, w);
        let det = self.s.m.bin(c, Bin::Add, u, det);
        let t = self.s.m.bin(c, Bin::Mul, u, az);
        let t2 = self.s.m.bin(c, Bin::Mul, v, bz);
        let t = self.s.m.bin(c, Bin::Add, t, t2);
        let t2 = self.s.m.bin(c, Bin::Mul, w, cz);
        let t = self.s.m.bin(c, Bin::Add, t, t2);
        // The distance is not negative: the numerator has the
        // denominator's sign (or is 0). Ordered compares: a denominator
        // of 0 or a NaN is a miss.
        let front = self.s.m.cmp(c, pred::OGT, det, fzero);
        let front_ahead = self.s.m.cmp(c, pred::OGE, t, fzero);
        let front = self.s.m.bin(c, Bin::And, front, front_ahead);
        let back = self.s.m.cmp(c, pred::OLT, det, fzero);
        let back_ahead = self.s.m.cmp(c, pred::OLE, t, fzero);
        let back = self.s.m.bin(c, Bin::And, back, back_ahead);
        let ahead = self.s.m.bin(c, Bin::Or, front, back);
        let hit = self.s.m.bin(c, Bin::And, inside, ahead);
        let miss = bvh::MISS.map(|f| self.s.m.f32(f.to_bits()));
        let out = [t, det, v, w];
        std::array::from_fn(|n| {
            let f = self.s.m.select(c, hit, out[n], miss[n]);
            self.as_int(f)
        })
    }
}
