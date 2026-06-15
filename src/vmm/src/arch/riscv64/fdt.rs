// Copyright 2025 Amazon.com, Inc. or its affiliates. All Rights Reserved.
// SPDX-License-Identifier: Apache-2.0

use std::ffi::CString;

use vm_fdt::{Error as VmFdtError, FdtWriter};
use vm_memory::{GuestMemoryError, GuestMemoryRegion};

use super::aia::Aia;
use super::layout;
use crate::arch::{
    MEM_32BIT_DEVICES_SIZE, MEM_32BIT_DEVICES_START, MEM_64BIT_DEVICES_SIZE,
    MEM_64BIT_DEVICES_START, PCI_MMIO_CONFIG_SIZE_PER_SEGMENT,
};
use crate::device_manager::DeviceManager;
use crate::device_manager::mmio::MMIODeviceInfo;
use crate::device_manager::pci_mngr::PciDevices;
use crate::initrd::InitrdConfig;
use crate::vstate::memory::{Address, GuestMemory, GuestMemoryMmap, GuestRegionType};

const AIA_PHANDLE: u32 = 1;
const MSI_PHANDLE: u32 = 3;

const ADDRESS_CELLS: u32 = 0x2;
const SIZE_CELLS: u32 = 0x2;

/// Errors thrown while configuring the Flattened Device Tree for riscv64.
#[derive(Debug, thiserror::Error, displaydoc::Display)]
pub enum FdtError {
    /// Create FDT error: {0}
    CreateFdt(#[from] VmFdtError),
    /// Failure in writing FDT in memory.
    WriteFdtToMemory(#[from] GuestMemoryError),
}

/// Creates the flattened device tree for this riscv64 microVM.
#[allow(clippy::too_many_arguments)]
pub fn create_fdt(
    guest_mem: &GuestMemoryMmap,
    vcpu_count: usize,
    cmdline: CString,
    device_manager: &DeviceManager,
    aia_device: &Aia,
    initrd: &Option<InitrdConfig>,
) -> Result<Vec<u8>, FdtError> {
    let mut fdt_writer = FdtWriter::new()?;

    let root = fdt_writer.begin_node("")?;
    fdt_writer.property_string("compatible", "linux,dummy-virt")?;
    fdt_writer.property_u32("#address-cells", ADDRESS_CELLS)?;
    fdt_writer.property_u32("#size-cells", SIZE_CELLS)?;
    fdt_writer.property_u32("interrupt-parent", AIA_PHANDLE)?;

    create_cpu_nodes(&mut fdt_writer, vcpu_count)?;
    create_memory_node(&mut fdt_writer, guest_mem)?;
    create_chosen_node(&mut fdt_writer, cmdline, initrd)?;
    create_aia_node(&mut fdt_writer, aia_device)?;
    create_timer_node(&mut fdt_writer, vcpu_count)?;
    create_serial_node(&mut fdt_writer)?;
    create_rtc_node(&mut fdt_writer)?;
    create_devices_node(&mut fdt_writer, device_manager)?;
    create_pci_nodes(&mut fdt_writer, &device_manager.pci_devices)?;

    fdt_writer.end_node(root)?;

    let fdt_final = fdt_writer.finish()?;
    Ok(fdt_final)
}

fn create_cpu_nodes(fdt: &mut FdtWriter, vcpu_count: usize) -> Result<(), FdtError> {
    let cpus = fdt.begin_node("cpus")?;
    fdt.property_u32("#address-cells", 0x1)?;
    fdt.property_u32("#size-cells", 0x0)?;
    fdt.property_u32("timebase-frequency", 10_000_000)?;

    for hart_id in 0..vcpu_count {
        let cpu = fdt.begin_node(&format!("cpu@{:#x}", hart_id))?;
        fdt.property_string("device_type", "cpu")?;
        fdt.property_string("compatible", "riscv")?;
        fdt.property_string("riscv,isa", "rv64imafdc")?;
        fdt.property_string("mmu-type", "riscv,sv48")?;
        fdt.property_u32("reg", hart_id as u32)?;
        fdt.property_u32("clock-frequency", 10_000_000)?;
        fdt.property_string("enable-method", "riscv,opensbi")?;
        fdt.end_node(cpu)?;
    }

    fdt.end_node(cpus)?;
    Ok(())
}

fn create_memory_node(fdt: &mut FdtWriter, guest_mem: &GuestMemoryMmap) -> Result<(), FdtError> {
    let dram_region = guest_mem
        .iter()
        .find(|region| region.region_type == GuestRegionType::Dram)
        .unwrap();
    let start_addr = dram_region
        .start_addr()
        .unchecked_add(layout::SYSTEM_MEM_SIZE);
    let mem_size = dram_region.len() - layout::SYSTEM_MEM_SIZE;

    let mem_reg_prop = &[start_addr.raw_value(), mem_size];
    let mem = fdt.begin_node("memory@ram")?;
    fdt.property_string("device_type", "memory")?;
    fdt.property_array_u64("reg", mem_reg_prop)?;
    fdt.end_node(mem)?;

    Ok(())
}

fn create_chosen_node(
    fdt: &mut FdtWriter,
    cmdline: CString,
    initrd: &Option<InitrdConfig>,
) -> Result<(), FdtError> {
    let chosen = fdt.begin_node("chosen")?;
    let cmdline_string = cmdline
        .into_string()
        .map_err(|_| vm_fdt::Error::InvalidString)?;
    fdt.property_string("bootargs", cmdline_string.as_str())?;

    if let Some(initrd_config) = initrd {
        fdt.property_u64("linux,initrd-start", initrd_config.address.raw_value())?;
        fdt.property_u64(
            "linux,initrd-end",
            initrd_config.address.raw_value() + initrd_config.size as u64,
        )?;
    }

    fdt.property_string(
        "stdout-path",
        &format!("uart@{:x}", layout::SERIAL_MEM_START),
    )?;

    fdt.end_node(chosen)?;
    Ok(())
}

fn create_aia_node(fdt: &mut FdtWriter, aia: &Aia) -> Result<(), FdtError> {
    let aplic_addr = aia.aplic_addr().raw_value();
    let aplic_size = 0x4000u64;

    let mut reg: Vec<u64> = vec![aplic_addr, aplic_size];
    for imsic_addr in aia.imsic_addrs() {
        reg.push(imsic_addr.raw_value());
        reg.push(0x1000u64);
    }

    let intc = fdt.begin_node("intc")?;
    fdt.property_string("compatible", "riscv,aia")?;
    fdt.property_null("interrupt-controller")?;
    fdt.property_u32("#interrupt-cells", 0x1)?;
    fdt.property_u32("phandle", AIA_PHANDLE)?;
    fdt.property_array_u64("reg", &reg)?;
    fdt.property_u32("riscv,num-sources", aia.nr_sources() as u32)?;
    fdt.property_u32("#address-cells", ADDRESS_CELLS)?;
    fdt.property_u32("#size-cells", SIZE_CELLS)?;
    fdt.property_null("ranges")?;

    let aplic = fdt.begin_node("aplic")?;
    fdt.property_string("compatible", "riscv,aplic")?;
    fdt.property_null("interrupt-controller")?;
    fdt.property_u32("#interrupt-cells", 0x0)?;
    fdt.property_array_u64("reg", &[aplic_addr, aplic_size])?;
    fdt.property_u32("riscv,num-sources", aia.nr_sources() as u32)?;
    fdt.property_u32("phandle", AIA_PHANDLE)?;
    fdt.end_node(aplic)?;

    for (hart_id, imsic_addr) in aia.imsic_addrs().iter().enumerate() {
        let imsic = fdt.begin_node(&format!("imsic@{:#x}", imsic_addr.raw_value()))?;
        fdt.property_string("compatible", "riscv,imsics")?;
        fdt.property_array_u64("reg", &[imsic_addr.raw_value(), 0x1000u64])?;
        fdt.property_u32("#interrupt-cells", 0x0)?;
        fdt.property_null("msi-controller")?;
        fdt.property_u32("phandle", MSI_PHANDLE + hart_id as u32)?;
        fdt.end_node(imsic)?;
    }

    fdt.end_node(intc)?;
    Ok(())
}

fn create_timer_node(fdt: &mut FdtWriter, vcpu_count: usize) -> Result<(), FdtError> {
    let timer_irq = layout::GSI_LEGACY_START + 5;

    let timer = fdt.begin_node("timer")?;
    fdt.property_string("compatible", "riscv,timer")?;
    fdt.property_null("always-on")?;
    let mut interrupts = Vec::with_capacity(vcpu_count);
    for _ in 0..vcpu_count {
        interrupts.push(timer_irq);
    }
    fdt.property_array_u32("interrupts", &interrupts)?;
    fdt.property_u32("interrupt-parent", AIA_PHANDLE)?;
    fdt.end_node(timer)?;

    Ok(())
}

fn create_serial_node(fdt: &mut FdtWriter) -> Result<(), FdtError> {
    let addr = layout::SERIAL_MEM_START;
    let len = crate::device_manager::mmio::MMIO_LEN;
    let serial_gsi = layout::GSI_LEGACY_START;

    let serial = fdt.begin_node(&format!("uart@{:x}", addr))?;
    fdt.property_string("compatible", "ns16550a")?;
    fdt.property_array_u64("reg", &[addr, len])?;
    fdt.property_array_u32("interrupts", &[serial_gsi])?;
    fdt.property_u32("interrupt-parent", AIA_PHANDLE)?;
    fdt.end_node(serial)?;

    Ok(())
}

fn create_rtc_node(fdt: &mut FdtWriter) -> Result<(), FdtError> {
    let addr = layout::RTC_MEM_START;
    let len = crate::device_manager::mmio::MMIO_LEN;

    let rtc = fdt.begin_node(&format!("rtc@{:x}", addr))?;
    fdt.property_string("compatible", "google,goldfish-rtc")?;
    fdt.property_array_u64("reg", &[addr, len])?;
    fdt.property_u32("interrupts", layout::GSI_LEGACY_START + 1)?;
    fdt.property_u32("interrupt-parent", AIA_PHANDLE)?;
    fdt.end_node(rtc)?;

    Ok(())
}

fn create_virtio_node(fdt: &mut FdtWriter, dev_info: &MMIODeviceInfo) -> Result<(), FdtError> {
    let virtio_mmio = fdt.begin_node(&format!("virtio_mmio@{:x}", dev_info.addr))?;
    fdt.property_null("dma-coherent")?;
    fdt.property_string("compatible", "virtio,mmio")?;
    fdt.property_array_u64("reg", &[dev_info.addr, dev_info.len])?;
    fdt.property_array_u32("interrupts", &[dev_info.gsi.unwrap()])?;
    fdt.property_u32("interrupt-parent", AIA_PHANDLE)?;
    fdt.end_node(virtio_mmio)?;

    Ok(())
}

fn create_devices_node(
    fdt: &mut FdtWriter,
    device_manager: &DeviceManager,
) -> Result<(), FdtError> {
    let mut virtio_info: Vec<MMIODeviceInfo> = device_manager
        .mmio_devices
        .virtio_devices
        .values()
        .map(|dev| dev.resources)
        .collect();
    virtio_info.sort_by_key(|a| a.addr);
    for info in &virtio_info {
        create_virtio_node(fdt, info)?;
    }

    Ok(())
}

fn create_pci_nodes(fdt: &mut FdtWriter, pci_devices: &PciDevices) -> Result<(), FdtError> {
    if pci_devices.pci_segment.is_none() {
        return Ok(());
    }

    let segment = pci_devices.pci_segment.as_ref().unwrap();

    let pci_node_name = format!("pci@{:x}", segment.mmio_config_address);

    let ranges = [
        0x200_0000u32,
        (MEM_32BIT_DEVICES_START >> 32) as u32,
        (MEM_32BIT_DEVICES_START & 0xffff_ffff) as u32,
        (MEM_32BIT_DEVICES_START >> 32) as u32,
        (MEM_32BIT_DEVICES_START & 0xffff_ffff) as u32,
        (MEM_32BIT_DEVICES_SIZE >> 32) as u32,
        (MEM_32BIT_DEVICES_SIZE & 0xffff_ffff) as u32,
        0x300_0000u32,
        (MEM_64BIT_DEVICES_START >> 32) as u32,
        (MEM_64BIT_DEVICES_START & 0xffff_ffff) as u32,
        (MEM_64BIT_DEVICES_START >> 32) as u32,
        (MEM_64BIT_DEVICES_START & 0xffff_ffff) as u32,
        (MEM_64BIT_DEVICES_SIZE >> 32) as u32,
        ((MEM_64BIT_DEVICES_SIZE & 0xffff_ffff) >> 32) as u32,
    ];

    let msi_map = [
        0x0,
        MSI_PHANDLE,
        segment.id as u32,
        0x100,
    ];

    let pci_node = fdt.begin_node(&pci_node_name)?;
    fdt.property_string("compatible", "pci-host-ecam-generic")?;
    fdt.property_string("device_type", "pci")?;
    fdt.property_array_u32("ranges", &ranges)?;
    fdt.property_array_u32("bus-range", &[0, 0])?;
    fdt.property_u32("linux,pci-domain", segment.id.into())?;
    fdt.property_u32("#address-cells", 3)?;
    fdt.property_u32("#size-cells", 2)?;
    fdt.property_array_u64(
        "reg",
        &[
            segment.mmio_config_address,
            PCI_MMIO_CONFIG_SIZE_PER_SEGMENT,
        ],
    )?;
    fdt.property_u32("#interrupt-cells", 1)?;
    fdt.property_null("interrupt-map")?;
    fdt.property_null("interrupt-map-mask")?;
    fdt.property_null("dma-coherent")?;
    fdt.property_array_u32("msi-map", &msi_map)?;
    fdt.property_u32("msi-parent", MSI_PHANDLE)?;

    Ok(fdt.end_node(pci_node)?)
}
