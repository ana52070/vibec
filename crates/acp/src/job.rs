//! Windows Job Object 进程树托管与 stderr 尾部 8 KB 排空器。

use std::collections::VecDeque;
use std::io::Read;
use std::process::{Child, ChildStderr, ChildStdin, ChildStdout, ExitStatus};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// 只保留子进程 stderr 尾部 8 KB，避免海量日志占内存或堵死管道。
pub const STDERR_TAIL_MAX: usize = 8 * 1024;

#[cfg(windows)]
pub struct JobObject(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
unsafe impl Send for JobObject {}
#[cfg(windows)]
unsafe impl Sync for JobObject {}

#[cfg(windows)]
impl JobObject {
    pub fn new() -> Option<Self> {
        use windows_sys::Win32::System::JobObjects::{
            CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        };
        let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if handle.is_null() {
            return None;
        }
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let ok = unsafe {
            SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if ok == 0 {
            unsafe {
                windows_sys::Win32::Foundation::CloseHandle(handle);
            }
            return None;
        }
        Some(Self(handle))
    }

    fn assign(&self, proc_handle: *mut std::ffi::c_void) -> bool {
        use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;
        unsafe { AssignProcessToJobObject(self.0, proc_handle) != 0 }
    }

    pub fn terminate(&self) {
        use windows_sys::Win32::System::JobObjects::TerminateJobObject;
        unsafe {
            let _ = TerminateJobObject(self.0, 1);
        }
    }
}

#[cfg(windows)]
impl Drop for JobObject {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                windows_sys::Win32::Foundation::CloseHandle(self.0);
            }
        }
    }
}

struct StderrState {
    buf: VecDeque<u8>,
    done: bool,
}

/// 持续排空子进程 stderr，只保留最后 `STDERR_TAIL_MAX` 字节。
#[derive(Clone)]
pub struct StderrTail {
    inner: Arc<(Mutex<StderrState>, Condvar)>,
}

impl StderrTail {
    pub fn spawn(stderr: Option<ChildStderr>) -> Self {
        let inner = Arc::new((
            Mutex::new(StderrState {
                buf: VecDeque::with_capacity(STDERR_TAIL_MAX),
                done: stderr.is_none(),
            }),
            Condvar::new(),
        ));
        if let Some(mut reader) = stderr {
            let shared = inner.clone();
            let _ = thread::Builder::new()
                .name("vibec-acp-stderr".to_string())
                .spawn(move || {
                    let mut chunk = [0u8; 4096];
                    loop {
                        match reader.read(&mut chunk) {
                            Ok(0) => break,
                            Ok(n) => {
                                let (lock, _) = &*shared;
                                let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
                                for &b in &chunk[..n] {
                                    if st.buf.len() >= STDERR_TAIL_MAX {
                                        st.buf.pop_front();
                                    }
                                    st.buf.push_back(b);
                                }
                            }
                            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                            Err(_) => break,
                        }
                    }
                    let (lock, cvar) = &*shared;
                    let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
                    st.done = true;
                    cvar.notify_all();
                });
        }
        Self { inner }
    }

    /// 把别处看到的一行也记进来，出错时一起显示。
    pub fn note(&self, line: &str) {
        let mut st = self.inner.0.lock().unwrap_or_else(|e| e.into_inner());
        for &b in line.as_bytes().iter().chain(b"\n") {
            if st.buf.len() >= STDERR_TAIL_MAX {
                st.buf.pop_front();
            }
            st.buf.push_back(b);
        }
    }

    pub fn wait_done(&self, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        let (lock, cvar) = &*self.inner;
        let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
        while !st.done {
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            let (next, _) = cvar
                .wait_timeout(st, deadline - now)
                .unwrap_or_else(|e| e.into_inner());
            st = next;
        }
    }

    pub fn tail(&self) -> String {
        let (lock, _) = &*self.inner;
        let st = lock.lock().unwrap_or_else(|e| e.into_inner());
        if st.buf.is_empty() {
            return String::new();
        }
        let bytes: Vec<u8> = st.buf.iter().copied().collect();
        // 丢弃头部可能被环形缓冲区截断的不完整 UTF-8 续字节
        let mut start = 0;
        while start < bytes.len() && (bytes[start] & 0b1100_0000) == 0b1000_0000 {
            start += 1;
        }
        String::from_utf8_lossy(&bytes[start..]).trim().to_string()
    }
}

/// 绑定了 Job Object 与 stderr 尾部采集的子进程包装。
pub struct ManagedChild {
    child: Mutex<Child>,
    #[cfg(windows)]
    job: Mutex<Option<JobObject>>,
    stderr: StderrTail,
}

impl ManagedChild {
    pub fn wrap(mut child: Child) -> Self {
        #[cfg(windows)]
        let job = {
            use std::os::windows::io::AsRawHandle;
            match JobObject::new() {
                Some(j) if j.assign(child.as_raw_handle()) => Some(j),
                _ => None,
            }
        };
        let stderr = StderrTail::spawn(child.stderr.take());
        Self {
            child: Mutex::new(child),
            #[cfg(windows)]
            job: Mutex::new(job),
            stderr,
        }
    }

    pub fn pid(&self) -> u32 {
        self.child.lock().unwrap_or_else(|e| e.into_inner()).id()
    }

    pub fn take_stdin(&self) -> Option<ChildStdin> {
        self.child
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .stdin
            .take()
    }

    pub fn take_stdout(&self) -> Option<ChildStdout> {
        self.child
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .stdout
            .take()
    }

    pub fn stderr_tail(&self) -> StderrTail {
        self.stderr.clone()
    }

    pub fn wait_timeout(&self, timeout: Duration) -> Option<ExitStatus> {
        let deadline = Instant::now() + timeout;
        loop {
            match self
                .child
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .try_wait()
            {
                Ok(Some(st)) => return Some(st),
                Ok(None) if Instant::now() < deadline => {
                    thread::sleep(Duration::from_millis(20));
                }
                _ => return None,
            }
        }
    }

    /// 终止整个进程树（Job Object 优先，再用 `Child::kill` 兜底）。
    pub fn kill_tree(&self) {
        #[cfg(windows)]
        if let Some(job) = self.job.lock().unwrap_or_else(|e| e.into_inner()).take() {
            job.terminate();
            drop(job);
        }
        let mut child = self.child.lock().unwrap_or_else(|e| e.into_inner());
        let _ = child.kill();
        let _ = child.wait();
    }
}

impl Drop for ManagedChild {
    fn drop(&mut self) {
        self.kill_tree();
    }
}
