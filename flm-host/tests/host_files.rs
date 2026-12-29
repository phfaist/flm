//! The host service `files` (`flm_host::host_files`) over the reader of qualified paths of the
//! host (`flm_host::roots`): the files it reads and records, and the paths it refuses.

use std::sync::Arc;

use flm_core::progress::Scope;
use flm_ext::engine::ExtensionIdentity;
use flm_ext::host::{HostAnswer, HostCaller, HostService, HostServiceError};
use flm_ext::paths::ExtensionsByName;
use flm_host::files::{BuildFiles, Files, MemoryFiles, ServiceFiles};
use flm_host::host_files::FilesService;
use flm_host::roots::Roots;
use serde_json::{Value, json};

fn caller() -> HostCaller {
    HostCaller {
        extension: ExtensionIdentity { identity: String::from("x.yaml"), stem: String::from("x"), name: String::from("x") },
        package: String::from("_"),
        caches: Default::default(),
        digest_input: Arc::from(Vec::new()),
    }
}

fn made(document: &str) -> (FilesService, ServiceFiles) {
    let files: Arc<dyn Files> = Arc::new(
        MemoryFiles::new()
            .with("doc/bib.json", "{}")
            .with("doc/sub/a.txt", "a")
            .with("other.txt", "o")
            .with("top.txt", "t"),
    );
    let service_files = ServiceFiles::new(files);
    (service(service_files.clone(), document), service_files)
}

/// The service over the document's folder `document` read through `files`, with no
/// extension and no file of `std`.
fn service(files: ServiceFiles, document: &str) -> FilesService {
    let std = Arc::new(flm_ext::MemoryFiles::new());
    FilesService::new(Arc::new(Roots::new(ExtensionsByName::new(), std, files, String::from(document))))
}

fn call(service: &FilesService, method: &str, path: &str) -> Result<HostAnswer, HostServiceError> {
    service.call(&caller(), method, &json!({ "path": path }), &Scope::none())
}

#[test]
fn a_file_of_the_document_folder_is_read_and_recorded() {
    let (service, service_files) = made("doc");
    let reads = BuildFiles::new(Arc::new(MemoryFiles::new().with("doc/bib.json", "{}")));
    let _attached = service_files.attach(reads.clone());
    assert_eq!(call(&service, "read_text", "doc:bib.json").unwrap(), HostAnswer::Data(json!("{}")));
    assert_eq!(call(&service, "read_text", "doc:./bib.json").unwrap(), HostAnswer::Data(json!("{}")));
    assert_eq!(call(&service, "read_bytes", "doc:bib.json").unwrap(), HostAnswer::Bytes(b"{}".to_vec()));
    let read: Vec<String> = reads.list().into_iter().map(|read| read.path).collect();
    assert_eq!(read, vec![String::from("doc/bib.json"); 3]);
}

#[test]
fn nothing_at_the_path_answers_null() {
    let (service, _) = made("doc");
    assert_eq!(call(&service, "read_text", "doc:missing.json").unwrap(), HostAnswer::Data(Value::Null));
    assert_eq!(call(&service, "read_bytes", "doc:missing.json").unwrap(), HostAnswer::Data(Value::Null));
}

#[test]
fn any_path_is_joined_to_the_document_folder_and_read() {
    let (service, service_files) = made("doc");
    let reads = BuildFiles::new(Arc::new(MemoryFiles::new().with("/top.txt", "t").with("~/home.txt", "h")));
    let _attached = service_files.attach(reads.clone());
    assert_eq!(call(&service, "read_text", "/top.txt").unwrap(), HostAnswer::Data(json!("t")));
    assert_eq!(call(&service, "read_text", "~/home.txt").unwrap(), HostAnswer::Data(json!("h")));
    assert_eq!(call(&service, "read_text", "doc:../other.txt").unwrap(), HostAnswer::Data(Value::Null));
    let read: Vec<String> = reads.list().into_iter().map(|read| read.path).collect();
    assert_eq!(read, ["/top.txt", "~/home.txt", "doc/../other.txt"]);
    let (service, _) = made("");
    assert_eq!(call(&service, "read_text", "doc:top.txt").unwrap(), HostAnswer::Data(json!("t")));
}

#[test]
fn a_file_that_is_not_utf8_is_refused_as_text() {
    let mut files = MemoryFiles::new();
    files.insert("doc/logo.png", vec![0xff_u8, 0xfe, 0x00]);
    let service = service(ServiceFiles::new(Arc::new(files)), "doc");
    assert!(call(&service, "read_text", "doc:logo.png").is_err());
    assert_eq!(call(&service, "read_bytes", "doc:logo.png").unwrap(), HostAnswer::Bytes(vec![0xff, 0xfe, 0x00]));
}

#[test]
fn a_path_with_no_root_or_a_method_other_than_the_reads_is_refused() {
    let (service, _) = made("doc");
    assert!(call(&service, "read_text", "bib.json").is_err());
    assert!(call(&service, "read_text", "self:bib.json").is_err());
    assert!(call(&service, "write", "doc:bib.json").is_err());
}

#[cfg(all(unix, feature = "fs"))]
#[test]
fn a_file_outside_the_folder_is_read_through_a_symbolic_link_or_a_climb() {
    use flm_host::files::DiskFiles;
    let root = std::env::temp_dir().join(format!("flm-host-files-{}", std::process::id()));
    let document = root.join("doc");
    std::fs::create_dir_all(&document).unwrap();
    std::fs::write(root.join("secret.txt"), "s").unwrap();
    let link = document.join("link.txt");
    let _ = std::fs::remove_file(&link);
    std::os::unix::fs::symlink(root.join("secret.txt"), &link).unwrap();
    let folder = flm_host::files::system::from_system(&document).unwrap();
    let service = service(ServiceFiles::new(Arc::new(DiskFiles)), &folder);
    let linked = call(&service, "read_text", "doc:link.txt");
    let climbed = call(&service, "read_text", "doc:../secret.txt");
    std::fs::remove_dir_all(&root).unwrap();
    assert_eq!(linked.unwrap(), HostAnswer::Data(json!("s")));
    assert_eq!(climbed.unwrap(), HostAnswer::Data(json!("s")));
}
