//! What the app uses of the computer, as the Task Manager would show it.
//!
//! Every second and a half it writes a line such as
//! `@usage {"cpu":2.1,"memory":310,"gpu":14.5,"video":820}` to standard error:
//! percent of the whole processor, megabytes, percent of the graphics card and
//! megabytes on it. A Mac has only one memory for both, so it says no `video`.
//! Not on Linux yet.

pub fn report() {
    #[cfg(windows)]
    std::thread::spawn(windows::watch);
    #[cfg(target_os = "macos")]
    std::thread::spawn(mac::watch);
}

#[cfg(target_os = "macos")]
mod mac {
    use std::{
        ffi::c_void,
        process::Command,
        time::{Duration, Instant},
    };

    #[repr(C)]
    #[derive(Default)]
    struct Clock {
        seconds: i64,
        nanoseconds: i64,
    }

    /// `rusage_info_v0`, the first version of what the system knows of a program.
    #[repr(C)]
    #[derive(Default)]
    struct Used {
        id: [u8; 16],
        before: [u64; 7],
        /// What the Activity Monitor shows as its memory.
        memory: u64,
        after: [u64; 2],
    }

    unsafe extern "C" {
        fn clock_gettime(clock: i32, time: *mut Clock) -> i32;
        fn proc_pid_rusage(process: i32, version: i32, used: *mut c_void) -> i32;
    }

    /// The clock that runs while any part of this program works.
    const OWN_WORK: i32 = 12;

    fn processor_time() -> f64 {
        let mut time = Clock::default();
        // SAFETY: `time` receives the answer.
        unsafe { clock_gettime(OWN_WORK, &mut time) };
        time.seconds as f64 + time.nanoseconds as f64 / 1e9
    }

    fn memory() -> u64 {
        let mut used = Used::default();
        // SAFETY: `used` has the layout and size of version 0.
        let failed = unsafe { proc_pid_rusage(std::process::id() as i32, 0, (&raw mut used).cast()) };
        if failed == 0 { used.memory } else { 0 }
    }

    /// Seconds that the graphics card has worked for this program. Only the
    /// list of the system's devices tells, which Apple's own tool reads.
    fn graphics_time() -> Option<f64> {
        let list = Command::new("/usr/sbin/ioreg")
            .args(["-w", "0", "-r", "-c", "AGXDeviceUserClient"])
            .output()
            .ok()?;
        time_of(&String::from_utf8_lossy(&list.stdout), std::process::id())
    }

    /// Adds up what the list says about one program.
    pub fn time_of(list: &str, process: u32) -> Option<f64> {
        let own = format!("\"pid {process}, ");
        let mut sum = None;
        for user in list.split("+-o ").filter(|user| user.contains(&own)) {
            for time in user.split("\"accumulatedGPUTime\"=").skip(1) {
                let end = time.find(|c: char| !c.is_ascii_digit()).unwrap_or(time.len());
                *sum.get_or_insert(0.0) += time[..end].parse::<f64>().ok()? / 1e9;
            }
        }
        sum
    }

    pub fn watch() {
        let cores = std::thread::available_parallelism().map_or(1, usize::from) as f64;
        let (mut worked, mut drawn, mut since) = (processor_time(), graphics_time(), Instant::now());
        loop {
            std::thread::sleep(Duration::from_millis(1500));
            let (work, drawing, now) = (processor_time(), graphics_time(), Instant::now());
            let seconds = now.duration_since(since).as_secs_f64();
            let gpu = drawing.zip(drawn).map(|(now, before)| (now - before) / seconds * 100.0);
            eprintln!(
                "@usage {{\"cpu\":{:.1},\"memory\":{:.0}{}}}",
                (work - worked) / seconds / cores * 100.0,
                memory() as f64 / 1048576.0,
                gpu.map(|gpu| format!(",\"gpu\":{:.1}", gpu.clamp(0.0, 100.0))).unwrap_or_default()
            );
            (worked, drawn, since) = (work, drawing, now);
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn only_the_own_time_on_the_graphics_card_counts() {
            let list = r#"+-o AGXDeviceUserClient  <class AGXDeviceUserClient>
    { "AppUsage" = ({"API"="Metal","accumulatedGPUTime"=1500000000},{"accumulatedGPUTime"=500000000})
      "IOUserClientCreator" = "pid 42, terrarium" }
+-o AGXDeviceUserClient  <class AGXDeviceUserClient>
    { "AppUsage" = ({"API"="Metal","accumulatedGPUTime"=9000000000})
      "IOUserClientCreator" = "pid 421, other" }"#;
            assert_eq!(time_of(list, 42), Some(2.0));
            assert_eq!(time_of(list, 4), None);
        }

        #[test]
        fn it_knows_its_own_memory_and_work() {
            let before = processor_time();
            let block = std::hint::black_box(vec![1u8; 64 << 20]);
            assert!(memory() > 64 << 20 && memory() < 64 << 30);
            assert!(block.iter().map(|&byte| byte as u64).sum::<u64>() == 64 << 20);
            assert!(processor_time() > before);
        }
    }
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
