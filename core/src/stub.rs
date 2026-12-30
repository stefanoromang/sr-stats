//! Sampler: owns the readers and the latest values. The UI reads the public fields directly
//! (no copies) and calls `update_*` only for what is on screen.

use crate::battery::BatteryReader;
use crate::bt::BtReader;
use crate::cpu::CpuReader;
use crate::disk::DiskReader;
use crate::gpu::GpuReader;
use crate::mem::MemReader;
use crate::net::NetReader;
use crate::procs::ProcReader;
use crate::smc::SmcReader;
use crate::*;

pub struct Sampler {
    cpu_r: CpuReader,
    gpu_r: GpuReader,
    mem_r: MemReader,
    disk_r: DiskReader,
    net_r: NetReader,
    bat_r: BatteryReader,
    smc_r: SmcReader,
    bt_r: BtReader,
    proc_r: ProcReader,
    pub cpu: Cpu,
    pub gpu: Gpu,
    pub gpu_ok: bool,
    pub mem: Memory,
    pub disk: Disk,
    pub net: Network,
    pub bat: Battery,
    pub sensors: Sensors,
    pub bt: Vec<BtDevice>,
    pub top_cpu: Vec<Proc>,
    pub top_mem: Vec<Proc>,
    pub top_disk: Vec<Proc>,
}

impl Default for Sampler {
    fn default() -> Self {
        Self::new()
    }
}

impl Sampler {
    pub fn new() -> Self {
        Self {
            cpu_r: CpuReader::new(),
            gpu_r: GpuReader::new(),
            mem_r: MemReader::new(),
            disk_r: DiskReader::new(),
            net_r: NetReader::new(),
            bat_r: BatteryReader::new(),
            smc_r: SmcReader::new(),
            bt_r: BtReader::new(),
            proc_r: ProcReader::new(),
            cpu: Cpu::default(),
            gpu: Gpu::default(),
            gpu_ok: false,
            mem: Memory::default(),
            disk: Disk::default(),
            net: Network::default(),
            bat: Battery::default(),
            sensors: Sensors::default(),
            bt: Vec::new(),
            top_cpu: Vec::new(),
            top_mem: Vec::new(),
            top_disk: Vec::new(),
        }
    }
    /// Usage since the previous call (first call: since boot).
    pub fn update_cpu(&mut self) {
        self.cpu_r.read(&mut self.cpu);
    }
    pub fn update_gpu(&mut self) {
        self.gpu_ok = self.gpu_r.read(&mut self.gpu);
    }
    pub fn update_memory(&mut self) {
        self.mem_r.read(&mut self.mem);
    }
    /// Space (refreshed every 30 s inside) and read/write rates since the previous call.
    pub fn update_disk(&mut self) {
        self.disk_r.read(&mut self.disk);
    }
    /// Rates since the previous call; `details` also fills addresses, router and DNS.
    pub fn update_network(&mut self, details: bool) {
        self.net_r.read(&mut self.net, details);
    }
    pub fn update_battery(&mut self) {
        self.bat_r.read(&mut self.bat);
    }
    /// SMC sensors: a few ms. Slow timer, or while the Sensors popup is open.
    pub fn update_sensors(&mut self) {
        self.smc_r.read(&mut self.sensors);
    }
    pub fn update_bluetooth(&mut self) {
        self.bt_r.read(&mut self.bt);
    }
    /// Top `n` by CPU and by memory. Costly: only while a CPU or Memory popup is open.
    pub fn update_processes(&mut self, n: usize) {
        self.proc_r.read(n, &mut self.top_cpu, &mut self.top_mem, &mut self.top_disk);
    }
}
