use std::{path::{Path,PathBuf},io};
use windows::Win32::{Foundation::{CloseHandle,ERROR_NO_MORE_FILES},System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot,Process32FirstW,Process32NextW,PROCESSENTRY32W,TH32CS_SNAPPROCESS}};

fn checked_data_dir(parent:&Path,identifier:&str)->io::Result<Option<PathBuf>> {
    if !parent.is_absolute() || identifier!="com.placeholder.reservoir" {return Err(io::Error::other("Invalid data location"));}
    let parent=parent.canonicalize()?;
    let child=parent.join(identifier);
    let meta=match std::fs::symlink_metadata(&child){Ok(v)=>v,Err(e) if e.kind()==io::ErrorKind::NotFound=>return Ok(None),Err(e)=>return Err(e)};
    use std::os::windows::fs::MetadataExt;
    if !meta.is_dir() || meta.file_attributes() & 0x400 != 0 || child.canonicalize()?!=parent.join(identifier) {return Err(io::Error::other("Redirected data location"));}
    Ok(Some(child))
}
fn app_is_running()->io::Result<bool> {
    unsafe {
        let handle=CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS,0).map_err(io::Error::other)?;
        let result=(||{
            let mut entry=PROCESSENTRY32W{dwSize:std::mem::size_of::<PROCESSENTRY32W>() as u32,..Default::default()};
            if Process32FirstW(handle,&mut entry).is_err(){return Err(io::Error::other("Process list unavailable"));}
            loop {
                let end=entry.szExeFile.iter().position(|c|*c==0).unwrap_or(entry.szExeFile.len());
                if String::from_utf16_lossy(&entry.szExeFile[..end]).eq_ignore_ascii_case("reservoir-desktop.exe"){return Ok(true);}
                if let Err(error)=Process32NextW(handle,&mut entry){return if error.code()==windows::core::HRESULT::from_win32(ERROR_NO_MORE_FILES.0){Ok(false)}else{Err(io::Error::other(error))};}
            }
        })();
        let _=CloseHandle(handle);result
    }
}
fn recycle_app_data()->io::Result<()> {
    if app_is_running()? {return Err(io::Error::other("Close Runnel before removing local data"));}
    let mut targets=Vec::new();
    for key in ["APPDATA","LOCALAPPDATA"] {
        let parent=std::env::var_os(key).ok_or_else(||io::Error::other("User data directory unavailable"))?;
        if let Some(target)=checked_data_dir(Path::new(&parent),"com.placeholder.reservoir")? {if !targets.contains(&target){targets.push(target);}}
    }
    // No permanent-delete fallback. Exported files and referenced originals stay outside these roots.
    if !targets.is_empty(){trash::delete_all(&targets).map_err(io::Error::other)?;}
    if targets.iter().any(|p|p.exists()){return Err(io::Error::other("Recycle operation incomplete"));}
    Ok(())
}
pub fn run_if_requested()->bool {
    let args:Vec<_>=std::env::args_os().skip(1).collect();
    if !args.iter().any(|a|a=="--recycle-app-data"){return false;}
    // Only the explicit uninstaller action is recognized; never accept caller-supplied target paths.
    let valid=args.len()==1 && std::env::current_exe().ok().and_then(|p|p.file_name().map(|n|n.to_string_lossy().into_owned())).is_some_and(|n|n.eq_ignore_ascii_case("reservoir-uninstall-helper.exe"));
    std::process::exit(if valid && recycle_app_data().is_ok(){0}else{2});
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn only_expected_direct_user_data_directory_is_allowed(){
        let dir=tempfile::tempdir().unwrap();
        assert!(checked_data_dir(dir.path(),"another-app").is_err());
        assert!(checked_data_dir(Path::new("relative"),"com.placeholder.reservoir").is_err());
        assert!(checked_data_dir(dir.path(),"com.placeholder.reservoir").unwrap().is_none());
        let data=dir.path().join("com.placeholder.reservoir");std::fs::create_dir(&data).unwrap();
        assert_eq!(checked_data_dir(dir.path(),"com.placeholder.reservoir").unwrap(),Some(data.canonicalize().unwrap()));
        std::fs::remove_dir(&data).unwrap();std::fs::write(&data,"not a directory").unwrap();
        assert!(checked_data_dir(dir.path(),"com.placeholder.reservoir").is_err());
    }
}
