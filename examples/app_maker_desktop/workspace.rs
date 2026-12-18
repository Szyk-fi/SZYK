//! App Maker is a data-only development workspace, never the main device's saves.
//! Initialize before constructing any runtime or spawning worker threads.
use std::path::{Path,PathBuf};
use std::fs;

pub struct Workspace{pub root:PathBuf,pub apps:PathBuf,pub library:PathBuf}
// Resolve existing ancestors even when the final directory does not exist.
// Production destinations may be symlinked or not yet created.
fn resolve_future(path:&Path)->Result<PathBuf,String>{
    match fs::symlink_metadata(path){
        Ok(_)=>path.canonicalize().map_err(|e|format!("{}: {e}",path.display())),
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{
            let parent=path.parent().ok_or_else(||format!("Cannot resolve {}",path.display()))?;
            let name=path.file_name().ok_or_else(||format!("Invalid path {}",path.display()))?;
            Ok(resolve_future(parent)?.join(name))
        }
        Err(e)=>Err(format!("{}: {e}",path.display())),
    }
}

// Inspect each component below the trusted canonical home directory. Do not
// follow a symlink, including one in an ancestor of an uncreated workspace.
fn inspect_path(home:&Path,path:&Path)->Result<(),String>{
    let relative=path.strip_prefix(home).map_err(|_|"Workspace path escaped HOME")?;
    let mut at=home.to_path_buf();
    for component in relative.components(){
        let std::path::Component::Normal(name)=component else{return Err("Invalid workspace path component".into());};
        at.push(name);
        match fs::symlink_metadata(&at){
            Ok(m) if m.is_dir()&&!m.file_type().is_symlink()=>{}
            Ok(_)=>return Err(format!("Workspace directory must not be a symlink or file: {}",at.display())),
            Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{}
            Err(e)=>return Err(format!("{}: {e}",at.display())),
        }
    }
    Ok(())
}
fn regular_dir(home:&Path,path:&Path)->Result<PathBuf,String>{
    inspect_path(home,path)?;
    fs::create_dir_all(path).map_err(|e|format!("{}: {e}",path.display()))?;
    inspect_path(home,path)?;
    let resolved=path.canonicalize().map_err(|e|e.to_string())?;
    if resolved!=path{return Err(format!("Workspace directory alias: {}",path.display()));}
    Ok(resolved)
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
fn overlaps(a:&Path,b:&Path)->bool{a.starts_with(b)||b.starts_with(a)}
fn prepare_workspace(home:&Path,base:&Path,production:&[PathBuf])->Result<(PathBuf,PathBuf,PathBuf,PathBuf,PathBuf),String>{
    let root=base.join("Sandbox");
    let library=base.join("App Library");
    let apps=root.join("apps");let saves=root.join("saves");let skills=root.join("skills");
    for p in [base,root.as_path(),library.as_path(),apps.as_path(),saves.as_path(),skills.as_path()]{inspect_path(home,p)?;}
    for p in production {
        let p=resolve_future(p)?;
        if overlaps(base,&p){return Err(format!("Workspace overlaps production path: {}",p.display()));}
    }
    // Existing directories must pass checks before new directories are created.
    for p in [&root,&library]{if p.is_dir(){check_tree(p)?;}}
    regular_dir(home,base)?;
    for p in [&root,&library,&apps,&saves,&skills]{regular_dir(home,p)?;}
    Ok((root,apps,saves,skills,library))
}
pub fn initialize()->Result<Workspace,String>{
    let home=std::env::var_os("HOME").ok_or("HOME is required for the App Maker workspace")?;
    let home=PathBuf::from(home).canonicalize().map_err(|e|format!("HOME: {e}"))?;
    let base=home.join(if cfg!(target_os="macos"){"Library/Application Support"}else{".local/share"}).join("SZYK/ROVE App Maker");
    // All checks precede mkdir, including checks of prospective paths.
    let repo=Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut production=vec![repo.join("apps"),repo.join("saves")];
    for key in ["PORTAMAX_SAVES_DIR","PORTAMAX_SD_APPS","ROVE_SKILLS_DIR"]{
        if let Some(p)=std::env::var_os(key){
            let path=PathBuf::from(p);
            if path.as_os_str().is_empty(){return Err(format!("Empty production path: {key}"));}
            production.push(if path.is_absolute(){path}else{std::env::current_dir().map_err(|e|e.to_string())?.join(path)});
        }
    }
    let (root,apps,saves,skills,library)=prepare_workspace(&home,&base,&production)?;
    // Override inherited production paths rather than respecting them.
    std::env::set_var("PORTAMAX_SAVES_DIR",&saves);
    std::env::set_var("PORTAMAX_SD_APPS",&apps);
    std::env::set_var("ROVE_SKILLS_DIR",&skills);
    std::env::set_var("ROVE_APP_MAKER_SANDBOX","1");
    Ok(Workspace{root,apps,library})
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn path_overlap_uses_components_not_string_prefixes(){
        assert!(overlaps(Path::new("/a/sandbox"),Path::new("/a/sandbox/apps")));
        assert!(!overlaps(Path::new("/a/sandbox"),Path::new("/a/sandbox-old")));
    }
    #[test]fn prospective_overlap_is_rejected_before_mkdir(){
        let temp=std::env::temp_dir().join(format!("rove-sandbox-overlap-{}",std::process::id()));
        fs::create_dir(&temp).unwrap();let home=temp.canonicalize().unwrap();
        let base=home.join("future/workspace");
        let prod=base.join("Sandbox/saves");
        assert!(prepare_workspace(&home,&base,&[prod]).is_err());
        assert!(!home.join("future").exists());
        fs::remove_dir_all(temp).unwrap();
    }
    #[cfg(unix)]
    #[test]fn ancestor_symlink_is_rejected_without_writing_through_it(){
        let temp=std::env::temp_dir().join(format!("rove-sandbox-alias-{}",std::process::id()));
        fs::create_dir(&temp).unwrap();let home=temp.canonicalize().unwrap();
        let production=home.join("production");fs::create_dir(&production).unwrap();
        std::os::unix::fs::symlink(&production,home.join("redirect")).unwrap();
        let base=home.join("redirect/workspace");
        assert!(prepare_workspace(&home,&base,&[production.clone()]).is_err());
        assert!(!production.join("workspace").exists());
        assert_eq!(fs::read_dir(&production).unwrap().count(),0);
        fs::remove_dir_all(temp).unwrap();
    }
    #[cfg(unix)]
    #[test]fn redirected_production_ancestor_is_checked_even_if_leaf_missing(){
        let temp=std::env::temp_dir().join(format!("rove-sandbox-prod-alias-{}",std::process::id()));
        fs::create_dir(&temp).unwrap();let home=temp.canonicalize().unwrap();
        let base=home.join("workspace");fs::create_dir(&base).unwrap();
        std::os::unix::fs::symlink(&base,home.join("prod")).unwrap();
        assert!(prepare_workspace(&home,&base,&[home.join("prod/future")]).is_err());
        assert!(!base.join("Sandbox").exists());
        fs::remove_dir_all(temp).unwrap();
    }
    #[cfg(unix)]
    #[test]fn tree_rejects_symlink_and_hard_link(){
        let path=std::env::temp_dir().join(format!("rove-sandbox-tree-{}",std::process::id()));
        fs::create_dir(&path).unwrap();
        fs::write(path.join("regular"),b"test").unwrap();
        check_tree(&path).unwrap();
        fs::hard_link(path.join("regular"),path.join("hard")).unwrap();
        assert!(check_tree(&path).is_err());
        fs::remove_file(path.join("hard")).unwrap();
        std::os::unix::fs::symlink(path.join("regular"),path.join("link")).unwrap();
        assert!(check_tree(&path).is_err());
        fs::remove_dir_all(path).unwrap();
    }
}
