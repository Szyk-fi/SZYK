//! App Maker is a data-only development workspace, never the main device's saves.
//! Initialize before constructing any runtime or spawning worker threads.
use std::path::{Path,PathBuf};
use std::fs;

pub struct Workspace{pub root:PathBuf,pub apps:PathBuf,pub library:PathBuf}
fn regular_dir(path:&Path)->Result<PathBuf,String>{
    fs::create_dir_all(path).map_err(|e|format!("{}: {e}",path.display()))?;
    let m=fs::symlink_metadata(path).map_err(|e|e.to_string())?;
    if m.file_type().is_symlink()||!m.is_dir(){return Err(format!("Workspace directory must not be a symlink: {}",path.display()));}
    path.canonicalize().map_err(|e|e.to_string())
}
fn check_tree(path:&Path)->Result<(),String>{
    for entry in fs::read_dir(path).map_err(|e|e.to_string())?{
        let entry=entry.map_err(|e|e.to_string())?;
        let kind=entry.file_type().map_err(|e|e.to_string())?;
        if kind.is_symlink()||(!kind.is_dir()&&!kind.is_file()){return Err(format!("Unexpected workspace entry: {}",entry.path().display()));}
        if kind.is_dir(){check_tree(&entry.path())?;}
        #[cfg(unix)]
        if kind.is_file(){
            use std::os::unix::fs::MetadataExt;
            if entry.metadata().map_err(|e|e.to_string())?.nlink()>1{return Err(format!("Hard-linked workspace file: {}",entry.path().display()));}
        }
    }
    Ok(())
}
pub fn initialize()->Result<Workspace,String>{
    let home=std::env::var_os("HOME").ok_or("HOME is required for the App Maker workspace")?;
    let base=PathBuf::from(home).join(if cfg!(target_os="macos"){"Library/Application Support"}else{".local/share"}).join("SZYK/ROVE App Maker");
    let base=regular_dir(&base)?;
    let root=regular_dir(&base.join("Sandbox"))?;
    let library=regular_dir(&base.join("App Library"))?;
    let apps=regular_dir(&root.join("apps"))?;
    let saves=regular_dir(&root.join("saves"))?;
    let skills=regular_dir(&root.join("skills"))?;
    for p in [&apps,&saves,&skills]{if p.parent()!=Some(root.as_path()){return Err("Workspace paths escaped sandbox".into());}}
    if root.parent()!=Some(base.as_path())||library.parent()!=Some(base.as_path())||root==library{return Err("Invalid workspace separation".into());}
    // Check existing entries before any application code may open them.
    check_tree(&root)?;check_tree(&library)?;
    // Override inherited production paths rather than respecting them.
    std::env::set_var("PORTAMAX_SAVES_DIR",&saves);
    std::env::set_var("PORTAMAX_SD_APPS",&apps);
    std::env::set_var("ROVE_SKILLS_DIR",&skills);
    std::env::set_var("ROVE_APP_MAKER_SANDBOX","1");
    Ok(Workspace{root,apps,library})
}
