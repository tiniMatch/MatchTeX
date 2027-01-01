//! Process-tree & memory sandbox for TeX compilation.
//! On Windows, processes are spawned CREATE_SUSPENDED, atomically assigned to a Win32 Job Object
//! with memory + process limits, and ONLY resumed after Job attachment succeeds. If any Job step
//! fails, the suspended process is immediately terminated (fail-closed, never runs unconstrained).

#[cfg(windows)]
mod platform {
    use std::mem::size_of;
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_ACTIVE_PROCESS, JOB_OBJECT_LIMIT_JOB_MEMORY,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, OpenThread, ResumeThread, TerminateProcess, CREATE_SUSPENDED,
        PROCESS_SET_QUOTA, PROCESS_TERMINATE, THREAD_SUSPEND_RESUME,
    };

    pub fn spawn_creation_flags() -> u32 {
        CREATE_SUSPENDED
    }

    pub struct SandboxGuard {
        job: HANDLE,
        pid: u32,
    }

    unsafe impl Send for SandboxGuard {}
    unsafe impl Sync for SandboxGuard {}

    fn kill_pid_handle(proc_handle: HANDLE, pid: u32) {
        unsafe {
            if !proc_handle.is_null() {
                let _ = TerminateProcess(proc_handle, 1);
            }
        }
        let _ = std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .output();
    }

    fn resume_process_threads(pid: u32) -> Result<(), String> {
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
            if snap == INVALID_HANDLE_VALUE || snap.is_null() {
                return Err(format!("CreateToolhelp32Snapshot failed: {}", GetLastError()));
            }
            let mut entry: THREADENTRY32 = std::mem::zeroed();
            entry.dwSize = size_of::<THREADENTRY32>() as u32;
            let mut resumed_any = false;
            if Thread32First(snap, &mut entry) != 0 {
                loop {
                    if entry.th32OwnerProcessID == pid {
                        let th = OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID);
                        if !th.is_null() {
                            if ResumeThread(th) != u32::MAX {
                                resumed_any = true;
                            }
                            CloseHandle(th);
                        }
                    }
                    if Thread32Next(snap, &mut entry) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snap);
            if resumed_any {
                Ok(())
            } else {
                Err(format!("未能恢复挂起的编译进程主线程 (pid={pid})"))
            }
        }
    }

    impl SandboxGuard {
        /// Fail-closed: attach suspended child process to Job Object with strict RAM/process limits, then resume.
        pub fn attach_and_resume(pid: u32, max_memory_mb: u64) -> Result<Self, String> {
            unsafe {
                let proc_handle = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid);
                if proc_handle.is_null() {
                    let err = GetLastError();
                    kill_pid_handle(null_mut(), pid);
                    return Err(format!("OpenProcess 失败 (err={err})，已拒绝放行未受限编译进程"));
                }

                let job = CreateJobObjectW(null_mut(), null_mut());
                if job.is_null() {
                    let err = GetLastError();
                    kill_pid_handle(proc_handle, pid);
                    CloseHandle(proc_handle);
                    return Err(format!("CreateJobObjectW 失败 (err={err})，已拒绝放行编译进程"));
                }

                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
                    | JOB_OBJECT_LIMIT_JOB_MEMORY
                    | JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
                info.BasicLimitInformation.ActiveProcessLimit = 32;
                info.JobMemoryLimit = (max_memory_mb as usize) * 1024 * 1024;

                if SetInformationJobObject(
                    job,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const _,
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                ) == 0
                {
                    let err = GetLastError();
                    kill_pid_handle(proc_handle, pid);
                    CloseHandle(proc_handle);
                    CloseHandle(job);
                    return Err(format!("SetInformationJobObject 失败 (err={err})，已拒绝放行编译进程"));
                }

                if AssignProcessToJobObject(job, proc_handle) == 0 {
                    let err = GetLastError();
                    kill_pid_handle(proc_handle, pid);
                    CloseHandle(proc_handle);
                    CloseHandle(job);
                    return Err(format!("AssignProcessToJobObject 失败 (err={err})，已拒绝放行编译进程"));
                }

                CloseHandle(proc_handle);

                if let Err(e) = resume_process_threads(pid) {
                    let _ = TerminateJobObject(job, 1);
                    CloseHandle(job);
                    return Err(e);
                }

                Ok(Self { job, pid })
            }
        }

        pub fn terminate_tree(&self) {
            unsafe {
                if !self.job.is_null() {
                    let _ = TerminateJobObject(self.job, 1);
                }
            }
            let _ = std::process::Command::new("taskkill")
                .args(["/PID", &self.pid.to_string(), "/T", "/F"])
                .output();
        }
    }

    impl Drop for SandboxGuard {
        fn drop(&mut self) {
            unsafe {
                if !self.job.is_null() {
                    CloseHandle(self.job);
                    self.job = null_mut();
                }
            }
        }
    }
}

#[cfg(not(windows))]
mod platform {
    pub struct SandboxGuard {
        pid: u32,
    }

    impl SandboxGuard {
        pub fn attach_and_resume(pid: u32, _max_memory_mb: u64) -> Result<Self, String> {
            Ok(Self { pid })
        }

        pub fn terminate_tree(&self) {
            let _ = std::process::Command::new("kill")
                .args(["-9", &format!("-{}", self.pid)])
                .output();
        }
    }
}

pub use platform::SandboxGuard;
#[cfg(windows)]
pub use platform::spawn_creation_flags;
