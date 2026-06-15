// Copyright 2025 Amazon.com, Inc. or its affiliates. All Rights Reserved.
// SPDX-License-Identifier: Apache-2.0

use std::fmt::Write;

use kvm_bindings::*;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// This macro computes the ID of a specific RISC-V ONE_REG register
/// similar to how the kernel C macro does.
macro_rules! riscv_config_reg {
    ($name: ident, $offset: expr) => {
        pub const $name: u64 = KVM_REG_RISCV as u64
            | KVM_REG_SIZE_U64 as u64
            | KVM_REG_RISCV_CONFIG as u64
            | ($offset as u64);
    };
}

macro_rules! riscv_csr_reg {
    ($name: ident, $offset: expr) => {
        pub const $name: u64 = KVM_REG_RISCV as u64
            | KVM_REG_SIZE_U64 as u64
            | KVM_REG_RISCV_CSR as u64
            | KVM_REG_RISCV_CSR_GENERAL as u64
            | ($offset as u64);
    };
}

macro_rules! riscv_core_reg {
    ($name: ident, $offset: expr) => {
        pub const $name: u64 = KVM_REG_RISCV as u64
            | KVM_REG_SIZE_U64 as u64
            | KVM_REG_RISCV_CORE as u64
            | ($offset as u64);
    };
}

macro_rules! riscv_timer_reg {
    ($name: ident, $offset: expr) => {
        pub const $name: u64 = KVM_REG_RISCV as u64
            | KVM_REG_SIZE_U64 as u64
            | KVM_REG_RISCV_TIMER as u64
            | ($offset as u64);
    };
}

// RISC-V config registers (type 1).
riscv_config_reg!(KVM_REG_RISCV_ISA, 0);
riscv_config_reg!(KVM_REG_RISCV_MVENDORID, 2);
riscv_config_reg!(KVM_REG_RISCV_MARCHID, 3);
riscv_config_reg!(KVM_REG_RISCV_MIMPID, 4);
riscv_config_reg!(KVM_REG_RISCV_SATP_MODE, 6);
riscv_config_reg!(KVM_REG_RISCV_ZICBOM_BLOCK_SIZE, 1);
riscv_config_reg!(KVM_REG_RISCV_ZICBOZ_BLOCK_SIZE, 5);

// RISC-V core registers (type 2). user_regs_struct has 32 fields (pc at 0).
// The CORE_REG macro uses offsetof(struct kvm_riscv_core, name) / sizeof(unsigned long).
riscv_core_reg!(KVM_REG_RISCV_CORE_PC, 0);
riscv_core_reg!(KVM_REG_RISCV_CORE_RA, 1);
riscv_core_reg!(KVM_REG_RISCV_CORE_SP, 2);
riscv_core_reg!(KVM_REG_RISCV_CORE_GP, 3);
riscv_core_reg!(KVM_REG_RISCV_CORE_TP, 4);
riscv_core_reg!(KVM_REG_RISCV_CORE_A0, 10);
riscv_core_reg!(KVM_REG_RISCV_CORE_A1, 11);
riscv_core_reg!(KVM_REG_RISCV_CORE_MODE, 32);

// RISC-V general CSR registers (type 3, subtype 0).
riscv_csr_reg!(KVM_REG_RISCV_CSR_SSTATUS, 0);
riscv_csr_reg!(KVM_REG_RISCV_CSR_SIE, 1);
riscv_csr_reg!(KVM_REG_RISCV_CSR_STVEC, 2);
riscv_csr_reg!(KVM_REG_RISCV_CSR_SSCRATCH, 3);
riscv_csr_reg!(KVM_REG_RISCV_CSR_SEPC, 4);
riscv_csr_reg!(KVM_REG_RISCV_CSR_SCAUSE, 5);
riscv_csr_reg!(KVM_REG_RISCV_CSR_STVAL, 6);
riscv_csr_reg!(KVM_REG_RISCV_CSR_SIP, 7);
riscv_csr_reg!(KVM_REG_RISCV_CSR_SATP, 8);
riscv_csr_reg!(KVM_REG_RISCV_CSR_SCOUNTEREN, 9);
riscv_csr_reg!(KVM_REG_RISCV_CSR_SENVCFG, 10);

// RISC-V timer registers (type 4).
riscv_timer_reg!(KVM_REG_RISCV_TIMER_FREQ, 0);
riscv_timer_reg!(KVM_REG_RISCV_TIMER_TIME, 1);
riscv_timer_reg!(KVM_REG_RISCV_TIMER_COMPARE, 2);
riscv_timer_reg!(KVM_REG_RISCV_TIMER_STATE, 3);

/// Special register ID for the SBI extension multi-register.
pub const KVM_REG_RISCV_SBI_EXT_MULTI: u64 = KVM_REG_RISCV as u64
    | KVM_REG_SIZE_U64 as u64
    | KVM_REG_RISCV_SBI_EXT as u64
    | KVM_REG_RISCV_SBI_MULTI_EN as u64;

/// Register size enum for riscv64 CPU registers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegSize {
    U32,
    U64,
    U128,
}

/// A RISC-V register reference obtained from the RegisterVec iterators.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Riscv64RegisterRef<'a> {
    pub id: u64,
    data: &'a [u8],
}

/// A mutable RISC-V register reference obtained from the RegisterVec iterators.
#[derive(Debug, PartialEq, Eq)]
pub struct Riscv64RegisterRefMut<'a> {
    pub id: u64,
    data: &'a mut [u8],
}

/// Storage for riscv64 registers with different sizes.
#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct Riscv64RegisterVec {
    ids: Vec<u64>,
    data: Vec<u8>,
}

impl Riscv64RegisterVec {
    pub fn len(&self) -> usize {
        self.ids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    pub fn push(&mut self, reg: Riscv64RegisterRef<'_>) {
        self.ids.push(reg.id);
        self.data.extend_from_slice(reg.data);
    }

    pub fn iter(&self) -> impl Iterator<Item = Riscv64RegisterRef<'_>> {
        Riscv64RegisterVecIterator {
            index: 0,
            offset: 0,
            ids: &self.ids,
            data: &self.data,
        }
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = Riscv64RegisterRefMut<'_>> {
        Riscv64RegisterVecIteratorMut {
            index: 0,
            offset: 0,
            ids: &self.ids,
            data: &mut self.data,
        }
    }

    pub fn manifacturer_id(&self) -> Option<u32> {
        self.iter()
            .find(|reg| reg.id == KVM_REG_RISCV_MVENDORID)
            .map(|reg| ((reg.value::<u64, 8>() >> 24) & 0xFF) as u32)
    }
}

impl Serialize for Riscv64RegisterVec {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        Serialize::serialize(&(&self.ids, &self.data), serializer)
    }
}

impl<'de> Deserialize<'de> for Riscv64RegisterVec {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let (ids, data): (Vec<u64>, Vec<u8>) = Deserialize::deserialize(deserializer)?;

        let mut total_size: usize = 0;
        for id in ids.iter() {
            let reg_size = RegSize::from(reg_size(*id)).byte_size();
            total_size += reg_size;
        }

        if total_size != data.len() {
            return Err(serde::de::Error::custom(
                "Failed to deserialize riscv64 registers. Sum of register sizes is not equal to \
                 registers data length",
            ));
        }

        Ok(Riscv64RegisterVec { ids, data })
    }
}

/// Iterator over `Riscv64RegisterVec`.
#[derive(Debug)]
pub struct Riscv64RegisterVecIterator<'a> {
    index: usize,
    offset: usize,
    ids: &'a [u64],
    data: &'a [u8],
}

impl<'a> Iterator for Riscv64RegisterVecIterator<'a> {
    type Item = Riscv64RegisterRef<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.index >= self.ids.len() {
            return None;
        }
        let id = self.ids[self.index];
        let size = RegSize::from(reg_size(id)).byte_size();
        let start = self.offset;
        let end = start + size;
        self.offset = end;
        self.index += 1;

        Some(Riscv64RegisterRef {
            id,
            data: &self.data[start..end],
        })
    }
}

/// Iterator over `Riscv64RegisterVec` with mutable values.
#[derive(Debug)]
pub struct Riscv64RegisterVecIteratorMut<'a> {
    index: usize,
    offset: usize,
    ids: &'a [u64],
    data: &'a mut [u8],
}

impl<'a> Iterator for Riscv64RegisterVecIteratorMut<'a> {
    type Item = Riscv64RegisterRefMut<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.index >= self.ids.len() {
            return None;
        }
        let id = self.ids[self.index];
        let size = RegSize::from(reg_size(id)).byte_size();
        let start = self.offset;
        let end = start + size;
        self.offset = end;
        self.index += 1;

        // Safety: we advance offset each iteration, giving exclusive access.
        let data = unsafe {
            std::slice::from_raw_parts_mut(self.data.as_mut_ptr().add(start), size)
        };

        Some(Riscv64RegisterRefMut { id, data })
    }
}

impl<'a> Riscv64RegisterRef<'a> {
    pub fn new(id: u64, bytes: &'a [u8]) -> Self {
        Riscv64RegisterRef { id, data: bytes }
    }

    pub fn size(&self) -> RegSize {
        RegSize::from(reg_size(self.id))
    }

    pub fn value<T: Copy + 'static, const SIZE: usize>(&self) -> T {
        assert_eq!(self.data.len(), SIZE);
        assert_eq!(std::mem::size_of::<T>(), SIZE);
        // Safety: data comes from KVM ONE_REG which guarantees alignment
        unsafe { std::ptr::read_unaligned(self.data.as_ptr() as *const T) }
    }

    pub fn value_str(&self) -> String {
        let mut s = String::new();
        write!(&mut s, "0x").ok();
        for byte in self.data.iter().rev() {
            write!(&mut s, "{byte:02x}").ok();
        }
        s
    }

    pub fn as_slice(&self) -> &[u8] {
        self.data
    }

    pub fn reg_size(&self) -> usize {
        self.data.len()
    }
}

impl<'a> Riscv64RegisterRefMut<'a> {
    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn size(&self) -> RegSize {
        RegSize::from(reg_size(self.id))
    }

    pub fn value<T: Copy + 'static, const SIZE: usize>(&self) -> T {
        assert_eq!(self.data.len(), SIZE);
        assert_eq!(std::mem::size_of::<T>(), SIZE);
        // Safety: data comes from KVM ONE_REG which guarantees alignment
        unsafe { std::ptr::read_unaligned(self.data.as_ptr() as *const T) }
    }

    pub fn set_value<T: Copy + 'static>(&mut self, val: T) {
        let size = std::mem::size_of::<T>();
        assert_eq!(self.data.len(), size);
        // Safety: data buffer is properly sized and aligned
        unsafe { std::ptr::write_unaligned(self.data.as_mut_ptr() as *mut T, val) }
    }

    pub fn as_slice(&self) -> &[u8] {
        self.data
    }

    pub fn value_str(&self) -> String {
        let mut s = String::new();
        write!(&mut s, "0x").ok();
        for byte in self.data.iter().rev() {
            write!(&mut s, "{byte:02x}").ok();
        }
        s
    }
}

impl From<RegSize> for u32 {
    fn from(reg: RegSize) -> u32 {
        match reg {
            RegSize::U32 => 4,
            RegSize::U64 => 8,
            RegSize::U128 => 16,
        }
    }
}

impl RegSize {
    pub fn byte_size(&self) -> usize {
        match self {
            RegSize::U32 => 4,
            RegSize::U64 => 8,
            RegSize::U128 => 16,
        }
    }
}

impl From<usize> for RegSize {
    fn from(size: usize) -> Self {
        match size {
            4 => RegSize::U32,
            8 => RegSize::U64,
            16 => RegSize::U128,
            _ => RegSize::U64,
        }
    }
}

/// Get the size of a register from its KVM register ID.
pub fn reg_size(id: u64) -> usize {
    let size_code = (id & KVM_REG_SIZE_MASK) >> KVM_REG_SIZE_SHIFT;
    match size_code {
        KVM_REG_SIZE_U32 => 4,
        KVM_REG_SIZE_U64 => 8,
        KVM_REG_SIZE_U128 => 16,
        _ => 8,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_register_id_construction() {
        assert_eq!(KVM_REG_RISCV_ISA & KVM_REG_ARCH_MASK as u64, KVM_REG_RISCV as u64);
        assert_eq!(KVM_REG_RISCV_CORE_PC & KVM_REG_ARCH_MASK as u64, KVM_REG_RISCV as u64);
        assert_eq!(KVM_REG_RISCV_CSR_SSTATUS & KVM_REG_ARCH_MASK as u64, KVM_REG_RISCV as u64);
    }

    #[test]
    fn test_push_and_iter() {
        let mut v = Riscv64RegisterVec::default();
        let reg_id = KVM_REG_RISCV_MVENDORID;
        let value: u64 = 0x1234_5678_9ABC_DEF0;

        let fake_bytes = value.to_le_bytes();
        v.push(Riscv64RegisterRef::new(reg_id, &fake_bytes));
        assert_eq!(v.len(), 1);

        let iter_reg = v.iter().next().unwrap();
        assert_eq!(iter_reg.id, reg_id);
        assert_eq!(iter_reg.value::<u64, 8>(), value);
    }
}
