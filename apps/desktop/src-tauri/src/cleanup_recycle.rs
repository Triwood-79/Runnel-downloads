//! Recycle only a fresh cleanup envelope and require Windows' recycle-bin receipt.
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use windows::{
    Win32::{System::Com::*, UI::Shell::*},
    core::{HRESULT, PCWSTR, Ref, implement},
};
#[implement(IFileOperationProgressSink)]
struct RecycleSink {
    expected: String,
    confirmed: Arc<AtomicBool>,
}
#[allow(non_snake_case, unused_variables)]
impl IFileOperationProgressSink_Impl for RecycleSink_Impl {
    fn StartOperations(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, result: HRESULT) -> windows::core::Result<()> {
        if result.is_err() {
            self.confirmed.store(false, Ordering::SeqCst)
        }
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostRenameItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreDeleteItem(&self, _: u32, _: Ref<IShellItem>) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostDeleteItem(
        &self,
        _: u32,
        item: Ref<IShellItem>,
        result: HRESULT,
        new_item: Ref<IShellItem>,
    ) -> windows::core::Result<()> {
        if let Some(item) = item.as_ref() {
            unsafe {
                if let Ok(name) = item.GetDisplayName(SIGDN_PARENTRELATIVE) {
                    let text = name.to_string().ok();
                    CoTaskMemFree(Some(name.0.cast()));
                    if text.as_deref() == Some(&self.expected) {
                        self.confirmed.store(
                            result.is_ok() && new_item.as_ref().is_some(),
                            Ordering::SeqCst,
                        );
                    }
                }
            }
        }
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn PostNewItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: &PCWSTR,
        _: u32,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> windows::core::Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
}
pub fn recycle_envelope(root: &Path, path: &Path) -> Result<(), String> {
    let root = root.canonicalize().map_err(|_| "recycle_failed")?;
    let path = path.canonicalize().map_err(|_| "recycle_failed")?;
    if path.parent() != Some(root.join("cleanup-staging").as_path())
        || !path.is_dir()
        || !path.join("restore-map.json").is_file()
    {
        return Err("recycle_failed".into());
    }
    let expected = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("recycle_failed")?
        .to_string();
    if ulid_check(&expected) == false {
        return Err("recycle_failed".into());
    }
    std::thread::spawn(move || unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .map_err(|_| "recycle_failed".to_string())?;
        let result = (|| {
            let operation: IFileOperation =
                CoCreateInstance(&FileOperation, None, CLSCTX_ALL).map_err(|_| "recycle_failed")?;
            operation
                .SetOperationFlags(
                    FOF_NO_UI | FOF_ALLOWUNDO | FOFX_RECYCLEONDELETE | FOFX_EARLYFAILURE,
                )
                .map_err(|_| "recycle_failed")?;
            let text = path.to_string_lossy();
            let text = text.strip_prefix("\\\\?\\").unwrap_or(&text);
            let wide = text.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
            let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None)
                .map_err(|_| "recycle_failed")?;
            let confirmed = Arc::new(AtomicBool::new(false));
            let sink: IFileOperationProgressSink = RecycleSink {
                expected,
                confirmed: confirmed.clone(),
            }
            .into();
            operation
                .DeleteItem(&item, &sink)
                .map_err(|_| "recycle_failed")?;
            operation
                .PerformOperations()
                .map_err(|_| "recycle_failed")?;
            if operation
                .GetAnyOperationsAborted()
                .map_err(|_| "recycle_failed")?
                .as_bool()
                || !confirmed.load(Ordering::SeqCst)
            {
                return Err("recycle_failed".to_string());
            }
            Ok(())
        })();
        CoUninitialize();
        result
    })
    .join()
    .map_err(|_| "recycle_failed".to_string())?
}
fn ulid_check(value: &str) -> bool {
    value.len() == 26
        && value
            .bytes()
            .all(|c| c.is_ascii_digit() || b"ABCDEFGHJKMNPQRSTVWXYZ".contains(&c))
}
