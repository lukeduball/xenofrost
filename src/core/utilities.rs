#[macro_export]
macro_rules! include_str_from_project_path {
    ($string:literal) => {
        include_str!(concat!(env!("CARGO_MANIFEST_DIR"), $string))
    };
}

#[macro_export]
macro_rules! include_bytes_from_project_path {
    ($string:literal) => {
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), $string))
    };
}

#[macro_export]
macro_rules! define_slot_key {
    ( $( $(#[$meta:meta])* $vis:vis struct $name:ident; )* ) => {
        $(
            $(#[$meta])*
            #[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
            $vis struct $name {
                index: u32,
                version: u32
            }

            impl $crate::core::utilities::SlotKey for $name {
                fn new(index: u32, version: u32) -> Self {
                    Self { index, version }
                }

                fn index(&self) -> u32 {
                    self.index
                }

                fn version(&self) -> u32 {
                    self.version
                }
            }
        )*
    };
}

use std::{
    cell::RefCell,
    collections::HashMap,
    marker::PhantomData,
    ops::{Deref, DerefMut, Index},
    rc::Rc,
};

pub(crate) use include_str_from_project_path;

pub struct Entry<T> {
    data: T,
    index_handle: Rc<RefCell<Option<usize>>>,
}

impl<T> Entry<T> {
    pub fn get_index(&self) -> Option<usize> {
        self.index_handle.borrow().clone()
    }

    pub fn get_index_handle(&self) -> Rc<RefCell<Option<usize>>> {
        Rc::clone(&self.index_handle)
    }

    pub fn set_index(&self, index: Option<usize>) {
        let mut index_handle_mut = self.index_handle.borrow_mut();
        *index_handle_mut = index;
    }
}

impl<T> Deref for Entry<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.data
    }
}

impl<T> DerefMut for Entry<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.data
    }
}

pub struct HandleVec<T> {
    vector: Vec<Entry<T>>,
}

impl<T> HandleVec<T> {
    pub fn new() -> Self {
        Self { vector: Vec::new() }
    }

    pub fn is_empty(&self) -> bool {
        self.vector.is_empty()
    }

    pub fn len(&self) -> usize {
        self.vector.len()
    }

    pub fn iter(&'_ self) -> std::slice::Iter<'_, Entry<T>> {
        self.vector.iter()
    }

    pub fn iter_mut(&'_ mut self) -> std::slice::IterMut<'_, Entry<T>> {
        self.vector.iter_mut()
    }

    pub fn swap_remove(&mut self, index_option: Option<usize>) -> Option<T> {
        if let Some(index) = index_option {
            let vec_size = self.vector.len();
            let removed = self.vector.swap_remove(index);
            if index != vec_size - 1 {
                self.vector[index].set_index(Some(index));
            }
            removed.set_index(None);
            return Some(removed.data);
        }

        println!("Attempting to remove object which has already been removed!");
        None
    }

    pub fn push(&mut self, object: T) {
        let index = self.vector.len();
        self.vector.push(Entry {
            data: object,
            index_handle: Rc::new(RefCell::new(Some(index))),
        });
    }
}

impl<T> Index<usize> for HandleVec<T> {
    type Output = Entry<T>;

    fn index(&self, index: usize) -> &Self::Output {
        &self.vector[index]
    }
}

impl<'a, T> IntoIterator for &'a HandleVec<T> {
    type Item = &'a Entry<T>;

    type IntoIter = std::slice::Iter<'a, Entry<T>>;

    fn into_iter(self) -> Self::IntoIter {
        self.vector.iter()
    }
}

impl<'a, T> IntoIterator for &'a mut HandleVec<T> {
    type Item = &'a mut Entry<T>;

    type IntoIter = std::slice::IterMut<'a, Entry<T>>;

    fn into_iter(self) -> Self::IntoIter {
        self.vector.iter_mut()
    }
}

impl<T> IntoIterator for HandleVec<T> {
    type Item = Entry<T>;
    type IntoIter = std::vec::IntoIter<Self::Item>;

    fn into_iter(self) -> Self::IntoIter {
        self.vector.into_iter()
    }
}

pub trait SlotKey: Copy + Eq {
    fn new(index: u32, version: u32) -> Self;
    fn index(&self) -> u32;
    fn version(&self) -> u32;
}

enum Slot<T> {
    Occupied {
        value: T,
        version: u32,
    },
    Vacant {
        next_free_index: Option<u32>,
        version: u32,
    },
}

pub struct SlotMap<K: SlotKey, T> {
    slots: Vec<Slot<T>>,
    free_head: Option<u32>,
    _marker: PhantomData<K>,
}

impl<K: SlotKey, T> SlotMap<K, T> {
    pub fn new() -> Self {
        Self {
            slots: Vec::new(),
            free_head: None,
            _marker: PhantomData,
        }
    }

    pub fn insert(&mut self, value: T) -> K {
        if let Some(index) = self.free_head {
            let (next_free_index, version) = match self.slots[index as usize] {
                Slot::Vacant {
                    next_free_index,
                    version,
                } => (next_free_index, version),
                Slot::Occupied { .. } => unreachable!("Corrupted free list!"),
            };

            self.free_head = next_free_index;
            self.slots[index as usize] = Slot::Occupied { value, version };

            K::new(index, version)
        } else {
            let index = self.slots.len() as u32;
            let version = 1;
            self.slots.push(Slot::Occupied { value, version });

            K::new(index, version)
        }
    }

    pub fn get(&self, key: K) -> Option<&T> {
        match self.slots.get(key.index() as usize)? {
            Slot::Occupied { value, version } if *version == key.version() => Some(value),
            _ => None,
        }
    }

    pub fn get_mut(&mut self, key: K) -> Option<&mut T> {
        match self.slots.get_mut(key.index() as usize)? {
            Slot::Occupied { value, version } if *version == key.version() => Some(value),
            _ => None,
        }
    }

    pub fn remove(&mut self, key: K) -> Option<T> {
        let slot = self.slots.get_mut(key.index() as usize)?;

        match slot {
            Slot::Occupied { version, .. } if *version == key.version() => {}
            _ => return None,
        };

        let next_version = key.version() + 1;
        let old_slot = std::mem::replace(
            slot,
            Slot::Vacant {
                next_free_index: self.free_head,
                version: next_version,
            },
        );

        self.free_head = Some(key.index());

        match old_slot {
            Slot::Occupied { value, .. } => Some(value),
            Slot::Vacant { .. } => unreachable!(),
        }
    }

    pub fn contains_key(&self, key: K) -> bool {
        if let Some(slot) = self.slots.get(key.index() as usize) {
            match slot {
                Slot::Occupied { version, .. } if *version == key.version() => return true,
                _ => {}
            }
        }

        false
    }
}

pub struct SecondarySlot<T> {
    value: T,
    version: u32,
}

pub struct SecondaryMap<K: SlotKey, T> {
    slots: Vec<Option<SecondarySlot<T>>>,
    _marker: PhantomData<K>,
}

impl<K: SlotKey, T> SecondaryMap<K, T> {
    pub fn new() -> Self {
        Self {
            slots: Vec::new(),
            _marker: PhantomData,
        }
    }

    pub fn insert(&mut self, key: K, value: T) -> Option<T> {
        // Grow this Vec if the original SlotMap has allocated higher indices
        if key.index() >= self.slots.len() as u32 {
            self.slots.resize_with(key.index() as usize + 1, || None);
        }

        let new_slot = SecondarySlot {
            value,
            version: key.version(),
        };

        match self.slots[key.index() as usize].replace(new_slot) {
            Some(old) if key.version() == old.version => Some(old.value),
            _ => None,
        }
    }

    pub fn get(&self, key: K) -> Option<&T> {
        match self.slots.get(key.index() as usize)? {
            Some(slot) if key.version() == slot.version => Some(&slot.value),
            _ => None,
        }
    }

    pub fn get_mut(&mut self, key: K) -> Option<&mut T> {
        match self.slots.get_mut(key.index() as usize)? {
            Some(slot) if key.version() == slot.version => Some(&mut slot.value),
            _ => None,
        }
    }

    pub fn remove(&mut self, key: K) -> Option<T> {
        let slot_option = self.slots.get_mut(key.index() as usize)?;

        match slot_option {
            Some(slot) if key.version() == slot.version => {
                slot_option.take().map(|slot| slot.value)
            }
            _ => None,
        }
    }

    pub fn retain<F>(&mut self, mut f: F)
    where
        F: FnMut(K, &mut T) -> bool,
    {
        for (index, slot) in self.slots.iter_mut().enumerate() {
            if let Some(entry) = slot {
                let key = K::new(index as u32, entry.version);

                if !f(key, &mut entry.value) {
                    *slot = None;
                }
            }
        }
    }
}

pub struct SparseSecondaryMap<K: SlotKey, T> {
    sparse_lookup_map: HashMap<u32, SecondarySlot<T>>,
    _marker: PhantomData<K>,
}

impl<K: SlotKey, T> SparseSecondaryMap<K, T> {
    pub fn new() -> Self {
        Self {
            sparse_lookup_map: HashMap::new(),
            _marker: PhantomData,
        }
    }

    pub fn insert(&mut self, key: K, value: T) -> Option<T> {
        match self.sparse_lookup_map.entry(key.index()) {
            std::collections::hash_map::Entry::Vacant(vacant_entry) => {
                vacant_entry.insert(SecondarySlot {
                    value,
                    version: key.version(),
                });
                None
            }
            std::collections::hash_map::Entry::Occupied(mut occupied_entry) => {
                let slot = occupied_entry.get_mut();
                if slot.version == key.version() {
                    Some(std::mem::replace(&mut slot.value, value))
                } else if slot.version < key.version() {
                    *slot = SecondarySlot {
                        value,
                        version: key.version(),
                    };
                    None
                } else {
                    None
                }
            }
        }
    }

    pub fn get(&self, key: K) -> Option<&T> {
        self.sparse_lookup_map
            .get(&key.index())
            .filter(|slot| slot.version == key.version())
            .map(|slot| &slot.value)
    }

    pub fn get_mut(&mut self, key: K) -> Option<&mut T> {
        self.sparse_lookup_map
            .get_mut(&key.index())
            .filter(|slot| slot.version == key.version())
            .map(|slot| &mut slot.value)
    }

    pub fn remove(&mut self, key: K) -> Option<T> {
        match self.sparse_lookup_map.entry(key.index()) {
            std::collections::hash_map::Entry::Occupied(occupied_entry)
                if occupied_entry.get().version == key.version() =>
            {
                Some(occupied_entry.remove().value)
            }
            _ => None,
        }
    }

    pub fn retain(&mut self, mut f: impl FnMut(K, &mut T) -> bool) {
        self.sparse_lookup_map.retain(|&index, slot| {
            let key = K::new(index, slot.version);
            f(key, &mut slot.value)
        });
    }
}

pub fn convert_seconds_to_frames(seconds: f32) -> u32 {
    let frames = seconds * 60.0;
    frames.ceil() as u32
}

//Timer value and count are in frames. There 60 frames a second.
pub struct Timer {
    count: u32,
    expire_time: u32,
}

impl Timer {
    pub fn create_timer_with_seconds(seconds: f32) -> Self {
        let timer_frames = convert_seconds_to_frames(seconds);
        Self::create_timer_from_update_frames(timer_frames)
    }

    pub fn create_timer_from_update_frames(frames: u32) -> Self {
        Self {
            count: 0,
            expire_time: frames,
        }
    }

    pub fn set_expire_time_from_seconds(&mut self, expire_time_sec: f32) {
        let timer_frames = convert_seconds_to_frames(expire_time_sec);
        self.set_expire_time_from_frames(timer_frames);
    }

    pub fn set_expire_time_from_frames(&mut self, expire_time: u32) {
        self.expire_time = expire_time;
    }

    pub fn run(&mut self) {
        if !self.is_timer_expired() {
            self.count += 1;
        }
    }

    pub fn is_timer_expired(&self) -> bool {
        self.count >= self.expire_time
    }

    pub fn initialize_timer(&mut self) {
        self.count = 0;
    }
}
