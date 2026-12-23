/// Win32 window manager for arranging, focusing, hiding, and restoring multiple `cuongbro-client.exe` windows.

#[cfg(windows)]
mod win {
    use std::collections::HashSet;
    use windows_sys::Win32::{
        Foundation::{BOOL, HWND, LPARAM, RECT},
        UI::WindowsAndMessaging::{
            EnumWindows, GetWindowTextLengthW, GetWindowThreadProcessId, IsWindowVisible,
            SPI_GETWORKAREA, SW_MINIMIZE, SW_RESTORE, SWP_NOACTIVATE, SWP_NOZORDER,
            SetForegroundWindow, SetWindowPos, ShowWindow, SystemParametersInfoW,
        },
    };

    struct CollectCtx {
        target_pids: HashSet<u32>,
        found: Vec<(u32, HWND)>,
    }

    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = unsafe { &mut *(lparam as *mut CollectCtx) };
        let mut pid: u32 = 0;
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut pid);
        }
        if ctx.target_pids.contains(&pid)
            && unsafe { IsWindowVisible(hwnd) } != 0
            && unsafe { GetWindowTextLengthW(hwnd) } > 0
        {
            if !ctx.found.iter().any(|(existing, _)| *existing == pid) {
                ctx.found.push((pid, hwnd));
            }
        }
        1
    }

    fn find_windows(pids: &[u32]) -> Vec<(u32, HWND)> {
        let mut ctx = CollectCtx {
            target_pids: pids.iter().copied().collect(),
            found: Vec::new(),
        };
        unsafe {
            EnumWindows(Some(enum_cb), (&mut ctx as *mut CollectCtx) as LPARAM);
        }
        // Preserve caller ordering of PIDs for predictable grid placement.
        let mut ordered = Vec::new();
        for &pid in pids {
            if let Some(pair) = ctx.found.iter().find(|(p, _)| *p == pid) {
                ordered.push(*pair);
            }
        }
        ordered
    }

    fn work_area() -> RECT {
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        unsafe {
            SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                (&mut rect as *mut RECT).cast(),
                0,
            );
        }
        rect
    }

    pub fn grid_dimensions(count: usize, preset: &str) -> (usize, usize) {
        let count = count.max(1);
        match preset {
            "2x2" => (2, 2),
            "3x2" => (3, 2),
            "4x2" => (4, 2),
            "4x3" => (4, 3),
            "5x2" => (5, 2),
            _ => {
                let cols = (count as f64).sqrt().ceil() as usize;
                let rows = count.div_ceil(cols.max(1));
                (cols.max(1), rows.max(1))
            }
        }
    }

    pub fn arrange_grid(pids: &[u32], preset: &str) -> usize {
        let windows = find_windows(pids);
        if windows.is_empty() {
            return 0;
        }
        let area = work_area();
        let total_w = (area.right - area.left).max(640);
        let total_h = (area.bottom - area.top).max(400);
        let (cols, rows) = grid_dimensions(windows.len(), preset);
        let cell_w = (total_w / cols as i32).max(320);
        let cell_h = (total_h / rows as i32).max(220);

        for (idx, &(_, hwnd)) in windows.iter().enumerate() {
            let col = (idx % cols) as i32;
            let row = ((idx / cols) % rows) as i32;
            let x = area.left + col * cell_w;
            let y = area.top + row * cell_h;
            unsafe {
                ShowWindow(hwnd, SW_RESTORE);
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    x,
                    y,
                    cell_w,
                    cell_h,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
        windows.len()
    }

    pub fn focus_pid(pid: u32) -> bool {
        let windows = find_windows(&[pid]);
        if let Some(&(_, hwnd)) = windows.first() {
            unsafe {
                ShowWindow(hwnd, SW_RESTORE);
                SetForegroundWindow(hwnd);
            }
            return true;
        }
        false
    }

    pub fn set_minimized(pids: &[u32], minimize: bool) -> usize {
        let windows = find_windows(pids);
        let cmd = if minimize { SW_MINIMIZE } else { SW_RESTORE };
        for &(_, hwnd) in &windows {
            unsafe {
                ShowWindow(hwnd, cmd);
            }
        }
        windows.len()
    }
}

#[cfg(not(windows))]
mod win {
    pub fn grid_dimensions(count: usize, preset: &str) -> (usize, usize) {
        let count = count.max(1);
        match preset {
            "2x2" => (2, 2),
            "3x2" => (3, 2),
            "4x2" => (4, 2),
            "4x3" => (4, 3),
            "5x2" => (5, 2),
            _ => {
                let cols = (count as f64).sqrt().ceil() as usize;
                let rows = count.div_ceil(cols.max(1));
                (cols.max(1), rows.max(1))
            }
        }
    }
    pub fn arrange_grid(_pids: &[u32], _preset: &str) -> usize {
        0
    }
    pub fn focus_pid(_pid: u32) -> bool {
        false
    }
    pub fn set_minimized(_pids: &[u32], _minimize: bool) -> usize {
        0
    }
}

pub use win::{arrange_grid, focus_pid, set_minimized};
#[cfg(test)]
use win::grid_dimensions;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_dimensions_compute_balanced_layouts() {
        assert_eq!(grid_dimensions(1, "auto"), (1, 1));
        assert_eq!(grid_dimensions(4, "auto"), (2, 2));
        assert_eq!(grid_dimensions(6, "auto"), (3, 2));
        assert_eq!(grid_dimensions(8, "4x2"), (4, 2));
    }
}
