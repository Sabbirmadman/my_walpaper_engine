//! What the app uses of the computer, as the Task Manager would show it.
//!
//! Every second and a half it writes a line such as
//! `@usage {"cpu":2.1,"memory":310,"gpu":14.5,"video":820}` to standard error:
//! percent of the whole processor, megabytes, percent of the graphics card and
//! megabytes on it. Windows only for now.

pub fn report() {
    #[cfg(windows)]
    std::thread::spawn(windows::watch);
}

#[cfg(windows)]
mod windows {
    use std::{
        ffi::c_void,
        ptr,
        time::{Duration, Instant},
    };

    type Handle = *mut c_void;

    #[repr(C)]
    #[derive(Default)]
    struct Memory {
        size: u32,
        page_faults: u32,
        peak_working_set: usize,
        working_set: usize,
        quotas: [usize; 4],
        page_file: usize,
        peak_page_file: usize,
        private: usize,
        private_working_set: usize,
        shared: u64,
    }

    /// One reading of a counter that has several.
    #[repr(C)]
    struct Reading {
        name: *const u16,
        status: u32,
        value: f64,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> Handle;
        fn GetProcessTimes(
            process: Handle,
            created: *mut u64,
            ended: *mut u64,
            kernel: *mut u64,
            user: *mut u64,
        ) -> i32;
        fn K32GetProcessMemoryInfo(process: Handle, memory: *mut Memory, size: u32) -> i32;
    }

    #[link(name = "pdh")]
    unsafe extern "system" {
        fn PdhOpenQueryW(source: *const u16, user: usize, query: *mut Handle) -> u32;
        fn PdhAddEnglishCounterW(query: Handle, path: *const u16, user: usize, counter: *mut Handle) -> u32;
        fn PdhCollectQueryData(query: Handle) -> u32;
        fn PdhGetFormattedCounterArrayW(
            counter: Handle,
            format: u32,
            size: *mut u32,
            count: *mut u32,
            items: *mut Reading,
        ) -> u32;
        fn PdhCloseQuery(query: Handle) -> u32;
    }

    const AS_NUMBERS: u32 = 0x200;

    /// Processor time used so far, in tenths of a microsecond.
    fn processor_time() -> u64 {
        let (mut created, mut ended, mut kernel, mut user) = (0, 0, 0, 0);
        // SAFETY: all four are valid places for the 8 bytes that each gets.
        unsafe { GetProcessTimes(GetCurrentProcess(), &mut created, &mut ended, &mut kernel, &mut user) };
        kernel + user
    }

    /// Bytes that only this app uses.
    fn memory() -> usize {
        let mut memory = Memory { size: size_of::<Memory>() as u32, ..Default::default() };
        // SAFETY: the size says how much may be written.
        let known = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut memory, memory.size) };
        if known != 0 { memory.private_working_set } else { 0 }
    }

    struct Query(Handle);

    impl Query {
        fn new() -> Option<Self> {
            let mut query = ptr::null_mut();
            // SAFETY: `query` receives the new query, which is closed on drop.
            (unsafe { PdhOpenQueryW(ptr::null(), 0, &mut query) } == 0).then_some(Self(query))
        }

        fn add(&self, path: &str) -> Option<Handle> {
            let path: Vec<u16> = path.encode_utf16().chain([0]).collect();
            let mut counter = ptr::null_mut();
            // SAFETY: the path ends with a zero and the query is open.
            (unsafe { PdhAddEnglishCounterW(self.0, path.as_ptr(), 0, &mut counter) } == 0).then_some(counter)
        }

        fn collect(&self) {
            // SAFETY: the query is open.
            unsafe { PdhCollectQueryData(self.0) };
        }

        /// The current numbers of a counter that belongs to this query.
        fn read(&self, counter: Option<Handle>) -> Vec<f64> {
            let Some(counter) = counter else { return Vec::new() };
            let (mut size, mut count) = (0, 0);
            // SAFETY: with a size of 0 it only says how much room is needed.
            unsafe {
                PdhGetFormattedCounterArrayW(counter, AS_NUMBERS, &mut size, &mut count, ptr::null_mut())
            };
            // The names are stored after the readings, in the same block.
            let mut block = vec![0u64; (size as usize).div_ceil(8)];
            let items = block.as_mut_ptr().cast::<Reading>();
            // SAFETY: the block is aligned and as large as was asked for.
            let done =
                unsafe { PdhGetFormattedCounterArrayW(counter, AS_NUMBERS, &mut size, &mut count, items) };
            if done != 0 || block.is_empty() {
                return Vec::new();
            }
            // SAFETY: it has just written `count` readings there.
            let readings = unsafe { std::slice::from_raw_parts(items, count as usize) };
            readings.iter().filter(|reading| reading.status <= 1).map(|reading| reading.value).collect()
        }
    }

    impl Drop for Query {
        fn drop(&mut self) {
            // SAFETY: the query is open, and isn't used afterwards.
            unsafe { PdhCloseQuery(self.0) };
        }
    }

    pub fn watch() {
        let cores = std::thread::available_parallelism().map_or(1, usize::from) as f64;
        let me = std::process::id();
        let (mut before, mut since) = (processor_time(), Instant::now());
        loop {
            // Opened anew each time, as parts of the graphics card come and go.
            let query = Query::new();
            let add = |path: String| query.as_ref().and_then(|query| query.add(&path));
            let busy = add(format!(r"\GPU Engine(pid_{me}_*)\Utilization Percentage"));
            let video = add(format!(r"\GPU Process Memory(pid_{me}_*)\Dedicated Usage"));
            if let Some(query) = &query {
                query.collect();
            }
            std::thread::sleep(Duration::from_millis(1500));
            if let Some(query) = &query {
                query.collect();
            }
            let read = |counter| query.as_ref().map(|query| query.read(counter)).unwrap_or_default();
            // The Task Manager also shows the busiest part.
            let gpu = read(busy).into_iter().fold(0.0, f64::max);
            let video: f64 = read(video).iter().sum();

            let (now, at) = (processor_time(), Instant::now());
            let used = (now - before) as f64 / 1e7 / at.duration_since(since).as_secs_f64();
            (before, since) = (now, at);
            eprintln!(
                "@usage {{\"cpu\":{:.1},\"memory\":{:.0},\"gpu\":{gpu:.1},\"video\":{:.0}}}",
                used / cores * 100.0,
                memory() as f64 / 1048576.0,
                video / 1048576.0
            );
        }
    }
}
