//! Raw readers for the task manager sampler: processes, CPU, memory, GPU,
//! disk, network, and names. Every reader fails soft (None / empty).

mod names;
mod perf;
mod proc;

pub use names::{Names, exe_path, file_description, needs_admin};
pub use perf::{
    Nvml, Pdh, memory, net_octets, net_octets_each_way, nvidia_luid, system_cpu, system_times,
};
pub use proc::ProcReader;
