use super::*;
use std::ops::{Deref, Index, IndexMut, Range};
// Sharing is in memory only. On disk these are the same array of command pairs and STEP text.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Journal(Vec<Rc<Op>>);
impl Serialize for Journal {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.collect_seq(self.iter())
    }
}
impl<'de> Deserialize<'de> for Journal {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        let mut j = Self::default();
        j.extend(Vec::<Op>::deserialize(d)?);
        Ok(j)
    }
}
impl Index<usize> for Journal {
    type Output = Op;
    fn index(&self, i: usize) -> &Op {
        &self.0[i]
    }
}
impl IndexMut<usize> for Journal {
    fn index_mut(&mut self, i: usize) -> &mut Op {
        Rc::make_mut(&mut self.0[i])
    }
}
impl Journal {
    pub(super) fn len(&self) -> usize {
        self.0.len()
    }
    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub(super) fn iter(&self) -> impl Iterator<Item = &Op> {
        self.0.iter().map(Rc::as_ref)
    }
    pub(super) fn iter_mut(&mut self) -> impl Iterator<Item = &mut Op> {
        self.0.iter_mut().map(Rc::make_mut)
    }
    pub(super) fn get(&self, i: usize) -> Option<&Op> {
        self.0.get(i).map(Rc::as_ref)
    }
    pub(super) fn get_mut(&mut self, i: usize) -> Option<&mut Op> {
        self.0.get_mut(i).map(Rc::make_mut)
    }
    pub(super) fn extend(&mut self, ops: Vec<Op>) {
        self.0.extend(ops.into_iter().map(Rc::new))
    }
    pub(super) fn clear(&mut self) {
        self.0.clear()
    }
    pub(super) fn starts_with(&self, x: &Self) -> bool {
        self.0.starts_with(&x.0)
    }
    pub(super) fn append_range(&mut self, x: &Self, r: Range<usize>) {
        self.0.extend_from_slice(&x.0[r])
    }
    #[cfg(test)]
    pub(super) fn last(&self) -> Option<&Op> {
        self.0.last().map(Rc::as_ref)
    }
    #[cfg(test)]
    pub(super) fn push(&mut self, op: Op) {
        self.0.push(Rc::new(op))
    }
}
#[derive(Clone, PartialEq)]
pub(super) struct StepData(Rc<String>);
impl Deref for StepData {
    type Target = String;
    fn deref(&self) -> &String {
        &self.0
    }
}
impl From<String> for StepData {
    fn from(s: String) -> Self {
        Self(Rc::new(s))
    }
}
impl Serialize for StepData {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(self)
    }
}
impl<'de> Deserialize<'de> for StepData {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        Ok(String::deserialize(d)?.into())
    }
}
impl Studio2 {
    pub(super) fn resume(&mut self, b: &Book) -> Result<Box<Session>> {
        if let Some(i) = self.recent.iter().position(|(key, _)| key == b) {
            return Ok(self.recent.swap_remove(i).1);
        }
        // A prefix can be reused only when the command boundaries and the external inputs match.
        let best = self
            .recent
            .iter()
            .filter(|(p, _)| {
                p.ops.len() < b.ops.len()
                    && b.ops.starts_with(&p.ops)
                    && b.actions.starts_with(&p.actions)
                    && p.variables == b.variables
                    && p.reference == b.reference
                    && p.source_ops == b.source_ops
                    && p.source_plane == b.source_plane
                    && p.source_world == b.source_world
                    && p.source_mount == b.source_mount
                    && p.reference_mount == b.reference_mount
                    && p.clips == b.clips
                    && (!p.actions.is_empty() || b.actions.is_empty())
            })
            .max_by_key(|(p, _)| p.ops.len());
        if let Some((p, s)) = best {
            let mut session = Box::new(s.scratch());
            b.play_from(&mut session, p.ops.len(), b.ops.len())?;
            return Ok(session);
        }
        b.replay()
    }
    pub(super) fn remember_session(&mut self) {
        if let (Some(key), Some(s)) = (self.cache.take(), self.session.take()) {
            if self.recent.len() >= 4 {
                self.recent.remove(0);
            }
            self.recent.push((key, s));
        }
    }
}
