use crate::{OutputError, failure};
use std::fs::File;

pub(crate) fn check(file: &File, directory: bool) -> Result<(), OutputError> {
    let m = file.metadata().map_err(failure)?;
    if (directory && !m.is_dir()) || (!directory && !m.is_file()) {
        return Err(OutputError::UnsafeTarget);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if m.uid() != rustix::process::geteuid().as_raw()
            || m.mode() & 0o022 != 0
            || (!directory && m.nlink() != 1)
        {
            return Err(OutputError::UnsafeTarget);
        }
        #[cfg(target_os = "macos")]
        macos::check_acl(file, false)?;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return Err(OutputError::UnsafeTarget);
        }
        if !directory
            && winapi_util::file::information(file)
                .map_err(failure)?
                .number_of_links()
                != 1
        {
            return Err(OutputError::UnsafeTarget);
        }
        windows::check_acl(file, false)?;
    }
    Ok(())
}

#[cfg(windows)]
pub(crate) fn check_archive_edit_file(file: &File) -> Result<(), OutputError> {
    use std::os::windows::fs::MetadataExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
    let metadata = file.metadata().map_err(failure)?;
    if !metadata.is_file()
        || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || winapi_util::file::information(file)
            .map_err(failure)?
            .number_of_links()
            != 1
    {
        return Err(OutputError::UnsafeTarget);
    }
    windows::check_archive_edit_acl(file)
}

#[cfg(windows)]
pub(crate) fn archive_edit_encrypted(file: &File) -> Result<bool, OutputError> {
    use std::os::windows::fs::MetadataExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_ENCRYPTED;
    // A newly staged replacement cannot carry the original file's EFS policy.
    Ok(file.metadata().map_err(failure)?.file_attributes() & FILE_ATTRIBUTE_ENCRYPTED != 0)
}

/// Temporary plaintext must also exclude unrelated readers, while ordinary
/// user-selected extraction targets keep their existing read-sharing policy.
pub(crate) fn check_confidential(file: &File, directory: bool) -> Result<(), OutputError> {
    check(file, directory)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if file.metadata().map_err(failure)?.mode() & 0o077 != 0 {
            return Err(OutputError::UnsafeTarget);
        }
    }
    #[cfg(target_os = "macos")]
    macos::check_acl(file, true)?;
    #[cfg(windows)]
    windows::check_acl(file, true)?;
    Ok(())
}
#[cfg(windows)]
pub(crate) fn secure_temporary_directory(file: &File) -> Result<(), OutputError> {
    check(file, true)?;
    windows::secure_temporary_directory(file)
}
#[cfg(windows)]
pub(crate) use windows::{check_protected_directory, protected_directory_descriptor};

#[cfg(windows)]
pub(crate) fn preserve_archive_access(source: &File, stage: &File) -> Result<(), OutputError> {
    windows::preserve_archive_access(source, stage)
}

#[cfg(target_os = "macos")]
pub(crate) use macos::preserve_archive_acl;

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod macos {
    use super::*;
    use std::os::fd::AsRawFd;
    use std::os::raw::{c_int, c_void};
    use std::ptr::null_mut;

    // macOS exposes extended ACLs through acl_get_fd_np, but libc does not
    // provide a portable Rust abstraction for this platform-specific API.
    unsafe extern "C" {
        fn acl_init(count: c_int) -> *mut c_void;
        fn acl_get_fd_np(fd: c_int, acl_type: c_int) -> *mut c_void;
        fn acl_set_fd_np(fd: c_int, acl: *mut c_void, acl_type: c_int) -> c_int;
        fn acl_valid(acl: *mut c_void) -> c_int;
        fn acl_get_entry(acl: *mut c_void, entry_id: c_int, entry: *mut *mut c_void) -> c_int;
        fn acl_get_tag_type(entry: *mut c_void, tag: *mut c_int) -> c_int;
        fn acl_get_permset_mask_np(entry: *mut c_void, permissions: *mut u64) -> c_int;
        fn acl_get_qualifier(entry: *mut c_void) -> *mut c_void;
        fn acl_free(obj: *mut c_void) -> c_int;
        fn mbr_uuid_to_id(uuid: *const u8, id: *mut libc::id_t, kind: *mut c_int) -> c_int;
        fn __error() -> *mut c_int;
    }
    const ACL_TYPE_EXTENDED: c_int = 0x0000_0100;
    const ACL_FIRST_ENTRY: c_int = 0;
    const ACL_NEXT_ENTRY: c_int = -1;
    const ACL_EXTENDED_ALLOW: c_int = 1;
    const ACL_EXTENDED_DENY: c_int = 2;
    const ID_TYPE_UID: c_int = 0;
    // sys/acl.h: read/list, execute/search, read attributes, read extended
    // attributes, read security and synchronize do not authorize modification.
    const READ_ONLY: u64 = (1 << 1) | (1 << 3) | (1 << 7) | (1 << 9) | (1 << 11) | (1 << 20);
    const KNOWN_PERMISSIONS: u64 = 0x3ffe | (1 << 20);

    struct Allocation(*mut c_void);
    impl Allocation {
        fn release(mut self) -> Result<(), OutputError> {
            let pointer = std::mem::replace(&mut self.0, null_mut());
            // SAFETY: only acl_get_fd_np/acl_get_qualifier allocations enter
            // this owner. Taking the pointer prevents a second free in Drop.
            if unsafe { acl_free(pointer) } == 0 {
                Ok(())
            } else {
                Err(OutputError::UnsafeTarget)
            }
        }
    }
    impl Drop for Allocation {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: error paths still own this unfreed ACL allocation;
                // success explicitly releases it and checks the cleanup result.
                unsafe { acl_free(self.0) };
            }
        }
    }

    fn current_user(entry: *mut c_void) -> Result<bool, OutputError> {
        // SAFETY: entry borrows the validated ACL and remains live throughout;
        // its returned qualifier is a separately owned 16-byte UUID allocation.
        let qualifier = unsafe { acl_get_qualifier(entry) };
        if qualifier.is_null() {
            return Err(OutputError::UnsafeTarget);
        }
        let qualifier = Allocation(qualifier);
        let mut id = 0;
        let mut kind = -1;
        // SAFETY: the qualifier holds a complete UUID; outputs are initialized
        // stack values. Resolve both real and synthetic UUIDs to their UID.
        let status = unsafe { mbr_uuid_to_id(qualifier.0.cast(), &mut id, &mut kind) };
        qualifier.release()?;
        if status != 0 {
            return Err(OutputError::UnsafeTarget);
        }
        Ok(kind == ID_TYPE_UID && id == rustix::process::geteuid().as_raw())
    }

    fn read_acl(file: &File) -> Result<Option<Allocation>, OutputError> {
        // SAFETY: the descriptor stays borrowed and live; this returns an owned
        // ACL snapshot, not pointers into filesystem state that can be mutated.
        let acl = unsafe { acl_get_fd_np(file.as_raw_fd(), ACL_TYPE_EXTENDED) };
        if acl.is_null() {
            // SAFETY: __error is the current thread's errno slot. Read it before
            // another native call can overwrite the failed query's error.
            let errno = unsafe { *__error() };
            return if errno == libc::ENOENT || errno == libc::ENODATA {
                Ok(None)
            } else {
                Err(OutputError::UnsafeTarget)
            };
        }
        Ok(Some(Allocation(acl)))
    }

    pub(crate) fn preserve_archive_acl(source: &File, stage: &File) -> Result<(), OutputError> {
        let acl = match read_acl(source)? {
            Some(acl) => acl,
            None if read_acl(stage)?.is_none() => return Ok(()),
            None => {
                // SAFETY: zero requests a new empty ACL, owned by this function.
                let empty = unsafe { acl_init(0) };
                if empty.is_null() {
                    return Err(OutputError::UnsafeTarget);
                }
                Allocation(empty)
            }
        };
        // SAFETY: the ACL is a live native allocation and the stage descriptor
        // is borrowed. Preserve inherited entries as well as explicit entries.
        // Only the replacement in the verified private workspace is changed.
        if unsafe { acl_valid(acl.0) } != 0
            || unsafe { acl_set_fd_np(stage.as_raw_fd(), acl.0, ACL_TYPE_EXTENDED) } != 0
        {
            return Err(OutputError::UnsafeTarget);
        }
        acl.release()
    }

    pub(super) fn check_acl(file: &File, confidential: bool) -> Result<(), OutputError> {
        let Some(acl) = read_acl(file)? else {
            return Ok(());
        };
        // SAFETY: this live ACL was allocated by acl_get_fd_np. Validate before
        // using Darwin's EINVAL end-of-iteration convention below.
        if unsafe { acl_valid(acl.0) } != 0 {
            return Err(OutputError::UnsafeTarget);
        }
        let mut entry_id = ACL_FIRST_ENTRY;
        // sys/acl.h bounds extended ACLs at ACL_MAX_ENTRIES (128). Include one
        // final query for the terminator; any other iteration error fails closed.
        for _ in 0..=128 {
            let mut entry = null_mut();
            // SAFETY: acl owns all borrowed entries; output storage is valid.
            if unsafe { acl_get_entry(acl.0, entry_id, &mut entry) } != 0 {
                if unsafe { *__error() } == libc::EINVAL {
                    return acl.release();
                }
                return Err(OutputError::UnsafeTarget);
            }
            if entry.is_null() {
                return Err(OutputError::UnsafeTarget);
            }
            entry_id = ACL_NEXT_ENTRY;
            let mut tag = 0;
            let mut permissions = 0;
            // SAFETY: validated, borrowed entry and initialized output slots.
            if unsafe { acl_get_tag_type(entry, &mut tag) } != 0
                || unsafe { acl_get_permset_mask_np(entry, &mut permissions) } != 0
                || permissions & !KNOWN_PERMISSIONS != 0
            {
                return Err(OutputError::UnsafeTarget);
            }
            match tag {
                ACL_EXTENDED_DENY => {}
                ACL_EXTENDED_ALLOW => {
                    // Inspect effective and inherit-only ACEs alike: permitting
                    // outsider mutation on future children is also unsafe. A
                    // current-user group can include other accounts, so only a
                    // user UUID resolving to the effective UID may modify or,
                    // for temporary plaintext, read inherited payloads.
                    let allowed_mask = if confidential { 0 } else { READ_ONLY };
                    if permissions & !allowed_mask != 0 && !current_user(entry)? {
                        return Err(OutputError::UnsafeTarget);
                    }
                }
                _ => return Err(OutputError::UnsafeTarget),
            }
        }
        Err(OutputError::UnsafeTarget)
    }
}

#[cfg(windows)]
#[allow(unsafe_code)] // Borrowed handles and kernel-owned ACL buffers, confined to this module.
mod windows {
    use super::*;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::ptr::{addr_of, null_mut};
    use windows_sys::Win32::Foundation::{GENERIC_EXECUTE, GENERIC_READ, LocalFree};
    use windows_sys::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1,
        SE_FILE_OBJECT, SetSecurityInfo,
    };
    use windows_sys::Win32::Security::*;
    use windows_sys::Win32::Storage::FileSystem::{FILE_GENERIC_EXECUTE, FILE_GENERIC_READ};
    use windows_sys::Win32::System::SystemServices::{
        ACCESS_ALLOWED_ACE_TYPE, ACCESS_DENIED_ACE_TYPE,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    pub(crate) struct Descriptor(PSECURITY_DESCRIPTOR);
    impl Descriptor {
        pub(crate) fn raw(&self) -> *const SECURITY_DESCRIPTOR {
            self.0.cast()
        }
    }
    impl Drop for Descriptor {
        fn drop(&mut self) {
            // SAFETY: GetSecurityInfo or SDDL conversion allocated with LocalAlloc;
            // its ACL pointers are no longer used when this owner is dropped.
            unsafe {
                LocalFree(self.0);
            }
        }
    }

    struct FileAccess {
        _descriptor: Descriptor,
        owner: PSID,
        acl: *mut ACL,
    }

    impl FileAccess {
        fn read(file: &File) -> Result<Self, OutputError> {
            let mut owner = null_mut();
            let mut acl = null_mut();
            let mut descriptor = null_mut();
            // SAFETY: READ_CONTROL on the borrowed handle authorizes this query. The
            // returned pointers stay valid while the allocated descriptor remains alive.
            let status = unsafe {
                GetSecurityInfo(
                    file.as_raw_handle(),
                    SE_FILE_OBJECT,
                    DACL_SECURITY_INFORMATION | OWNER_SECURITY_INFORMATION,
                    &mut owner,
                    null_mut(),
                    &mut acl,
                    null_mut(),
                    &mut descriptor,
                )
            };
            let descriptor = Descriptor(descriptor);
            if status != 0
                || descriptor.0.is_null()
                || owner.is_null()
                || acl.is_null()
                // SAFETY: successful GetSecurityInfo returned descriptor-owned structures.
                || unsafe { IsValidSid(owner) == 0 || IsValidAcl(acl) == 0 }
            {
                return Err(OutputError::UnsafeTarget);
            }
            Ok(Self {
                _descriptor: descriptor,
                owner,
                acl,
            })
        }

        fn same_owner(&self, other: &Self) -> bool {
            // SAFETY: both descriptors own validated SIDs for the duration of the call.
            unsafe { EqualSid(self.owner, other.owner) != 0 }
        }

        fn same_policy(&self, other: &Self) -> bool {
            fn entries(acl: *mut ACL) -> Option<Vec<Vec<u8>>> {
                let mut entries = Vec::new();
                // SAFETY: the validated ACL remains live; GetAce returns entries
                // bounded by IsValidAcl and their validated header sizes.
                unsafe {
                    for index in 0..u32::from((*acl).AceCount) {
                        let mut ptr = null_mut();
                        if GetAce(acl, index, &mut ptr) == 0 || ptr.is_null() {
                            return None;
                        }
                        let len = usize::from((*ptr.cast::<ACE_HEADER>()).AceSize);
                        if len < std::mem::size_of::<ACE_HEADER>() {
                            return None;
                        }
                        let mut entry = std::slice::from_raw_parts(ptr.cast::<u8>(), len).to_vec();
                        // Windows can make inherited ACEs explicit and collapse
                        // adjacent identical entries while protecting a DACL.
                        entry[1] &= !(INHERITED_ACE as u8);
                        if entries.last() != Some(&entry) {
                            entries.push(entry);
                        }
                    }
                }
                Some(entries)
            }
            self.same_owner(other)
                && entries(self.acl).is_some_and(|a| Some(a) == entries(other.acl))
        }
    }

    pub(super) fn preserve_archive_access(source: &File, stage: &File) -> Result<(), OutputError> {
        let policy = FileAccess::read(source)?;
        // The protected workspace prevents pathname access to the stage even
        // when the original file grants read or modification to other accounts.
        if !policy.same_owner(&FileAccess::read(stage)?) {
            return Err(OutputError::UnsafeTarget);
        }
        // SAFETY: the stage handle has WRITE_DAC and the validated ACL stays live.
        // Protect the copy so the private workspace cannot contribute additional ACEs.
        let status = unsafe {
            SetSecurityInfo(
                stage.as_raw_handle(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                policy.acl,
                null_mut(),
            )
        };
        if status != 0 || !policy.same_policy(&FileAccess::read(stage)?) {
            return Err(OutputError::UnsafeTarget);
        }
        if !policy.same_policy(&FileAccess::read(source)?) {
            return Err(OutputError::TargetChanged);
        }
        Ok(())
    }

    #[cfg(test)]
    #[test]
    fn archive_replacement_preserves_access_from_the_original_file() {
        use std::io::Write;

        let fixture = crate::tests::Owned::new();
        let path = fixture.0.join("archive.zip");
        std::fs::write(&path, b"original").unwrap();
        let original = File::open(&path).unwrap();
        let identity = crate::FileIdentity::read(&original).unwrap();
        let policy = FileAccess::read(&original).unwrap();
        drop(original);

        let update = crate::ArchiveUpdate::open(&path, identity).unwrap();
        let mut workspace = update.workspace(1).unwrap();
        let mut stage = workspace.stage().unwrap();
        stage.write_all(b"replacement").unwrap();
        check_confidential(&stage.verification_reader().unwrap(), false).unwrap();
        update.commit(&mut workspace, stage).unwrap();
        workspace.cleanup().unwrap();

        assert_eq!(std::fs::read(&path).unwrap(), b"replacement");
        assert!(policy.same_policy(&FileAccess::read(&File::open(&path).unwrap()).unwrap()));
    }

    #[cfg(test)]
    #[test]
    fn archive_edit_preserves_shared_file_access() {
        use std::io::Write;
        let fixture = crate::tests::Owned::new();
        let path = fixture.0.join("archive.zip");
        std::fs::write(&path, b"original").unwrap();
        let acl = std::process::Command::new("icacls")
            .arg(&path)
            .args(["/grant:r", "*S-1-1-0:(R)"])
            .output()
            .unwrap();
        assert!(acl.status.success());
        let original = File::open(&path).unwrap();
        let identity = crate::FileIdentity::read(&original).unwrap();
        let policy = FileAccess::read(&original).unwrap();
        drop(original);
        let update = crate::ArchiveUpdate::open(&path, identity).unwrap();
        let mut workspace = update.workspace(2).unwrap();
        let mut stage = workspace.stage().unwrap();
        stage.write_all(b"replacement").unwrap();
        check_confidential(&stage.verification_reader().unwrap(), false).unwrap();
        update.commit(&mut workspace, stage).unwrap();
        workspace.cleanup().unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"replacement");
        assert!(policy.same_policy(&FileAccess::read(&File::open(&path).unwrap()).unwrap()));
    }

    pub(crate) fn protected_directory_descriptor() -> Result<Descriptor, OutputError> {
        // OWNER RIGHTS applies to the verified owner and is inherited by children.
        let sddl = "D:P(A;OICI;FA;;;OW)(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)\0"
            .encode_utf16()
            .collect::<Vec<_>>();
        let mut descriptor = null_mut();
        // SAFETY: fixed NUL-terminated UTF-16 input, initialized output slot;
        // the allocated descriptor stays live through SetSecurityInfo below.
        let converted = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                null_mut(),
            )
        };
        let descriptor = Descriptor(descriptor);
        if converted == 0 || descriptor.0.is_null() {
            return Err(OutputError::UnsafeTarget);
        }
        Ok(descriptor)
    }

    pub(crate) fn check_protected_directory(file: &File) -> Result<(), OutputError> {
        let access = FileAccess::read(file)?;
        let mut control = 0;
        let mut revision = 0;
        // SAFETY: the live descriptor owns the returned ACL and both output slots are initialized.
        if unsafe {
            GetSecurityDescriptorControl(access._descriptor.0, &mut control, &mut revision)
        } == 0
            || control & SE_DACL_PROTECTED == 0
        {
            return Err(OutputError::UnsafeTarget);
        }
        check_policy(&access, true)
    }

    pub(super) fn secure_temporary_directory(file: &File) -> Result<(), OutputError> {
        // A freshly created empty directory is protected before writing plaintext.
        let descriptor = protected_directory_descriptor()?;
        let mut present = 0;
        let mut defaulted = 0;
        let mut acl = null_mut();
        // SAFETY: live native descriptor and initialized output slots. Reject a
        // null/absent DACL explicitly; it would otherwise grant everyone access.
        if unsafe {
            GetSecurityDescriptorDacl(descriptor.0, &mut present, &mut acl, &mut defaulted)
        } == 0
            || present == 0
            || acl.is_null()
            || unsafe { IsValidAcl(acl) } == 0
        {
            return Err(OutputError::UnsafeTarget);
        }
        // SAFETY: the file handle and ACL allocation are live. Change only this
        // empty directory's DACL; failure stops allocation before payload output.
        let status = unsafe {
            SetSecurityInfo(
                file.as_raw_handle(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                acl,
                null_mut(),
            )
        };
        if status != 0 {
            return Err(OutputError::UnsafeTarget);
        }
        check_acl(file, true)
    }
    pub(super) fn check_acl(file: &File, confidential: bool) -> Result<(), OutputError> {
        check_policy(&FileAccess::read(file)?, confidential)
    }

    pub(super) fn check_archive_edit_acl(file: &File) -> Result<(), OutputError> {
        FileAccess::read(file).map(|_| ())
    }

    fn check_policy(access: &FileAccess, confidential: bool) -> Result<(), OutputError> {
        let FileAccess { owner, acl, .. } = *access;
        let mut token = null_mut();
        // SAFETY: pseudo process handle is valid; token receives an owned handle
        // and is closed by OwnedHandle even when later checks fail.
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
            return Err(OutputError::UnsafeTarget);
        }
        let token = unsafe { OwnedHandle::from_raw_handle(token) };
        let mut needed = 0;
        // SAFETY: zero-length query only writes the required size.
        unsafe {
            GetTokenInformation(token.as_raw_handle(), TokenUser, null_mut(), 0, &mut needed);
        }
        if needed == 0 || needed > 65536 {
            return Err(OutputError::UnsafeTarget);
        }
        let mut user = vec![0u64; (needed as usize).div_ceil(8)];
        // SAFETY: aligned allocation contains at least needed bytes; successful
        // TOKEN_USER and its SID remain valid while user is alive.
        if unsafe {
            GetTokenInformation(
                token.as_raw_handle(),
                TokenUser,
                user.as_mut_ptr().cast(),
                needed,
                &mut needed,
            )
        } == 0
        {
            return Err(OutputError::UnsafeTarget);
        }
        let user_sid = unsafe { (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid };
        let mut allowed = Vec::new();
        for kind in [
            WinLocalSystemSid,
            WinBuiltinAdministratorsSid,
            WinCreatorOwnerSid,
            // OWNER RIGHTS applies to the object's owner, checked separately
            // below; it never makes an unrelated owner trusted.
            WinCreatorOwnerRightsSid,
        ] {
            let mut sid = vec![0u32; 17];
            let mut length = 68;
            // SAFETY: documented SECURITY_MAX_SID_SIZE allocation with DWORD
            // alignment; no domain SID is required for these well-known types.
            if unsafe { CreateWellKnownSid(kind, null_mut(), sid.as_mut_ptr().cast(), &mut length) }
                == 0
            {
                return Err(OutputError::UnsafeTarget);
            }
            allowed.push(sid);
        }
        // The owner can change a DACL even without an explicit allow ACE. An
        // unrelated owner therefore cannot make this a private grant by briefly
        // exposing only our SID. SYSTEM/Administrators are trusted platform actors.
        let trusted_owner = unsafe { EqualSid(owner, user_sid) != 0 }
            || allowed[..2]
                .iter()
                .any(|known| unsafe { EqualSid(owner, known.as_ptr().cast_mut().cast()) != 0 });
        if !trusted_owner {
            return Err(OutputError::UnsafeTarget);
        }
        // SAFETY: kernel returned an ACL in its owned descriptor. IsValidAcl and
        // GetAce validate the records before any type-specific field is read.
        if unsafe { IsValidAcl(acl) } == 0 {
            return Err(OutputError::UnsafeTarget);
        }
        let count = unsafe { (*acl).AceCount };
        for index in 0..u32::from(count) {
            let mut ace = null_mut();
            if unsafe { GetAce(acl, index, &mut ace) } == 0 {
                return Err(OutputError::UnsafeTarget);
            }
            let header = unsafe { &*ace.cast::<ACE_HEADER>() };
            if u32::from(header.AceType) == ACCESS_DENIED_ACE_TYPE {
                continue;
            }
            if u32::from(header.AceType) != ACCESS_ALLOWED_ACE_TYPE || header.AceSize < 16 {
                return Err(OutputError::UnsafeTarget);
            }
            let entry = ace.cast::<ACCESS_ALLOWED_ACE>();
            let sid = unsafe { addr_of!((*entry).SidStart).cast_mut().cast() };
            if unsafe { IsValidSid(sid) } == 0 {
                return Err(OutputError::UnsafeTarget);
            }
            if unsafe { GetLengthSid(sid) } > u32::from(header.AceSize) - 8 {
                return Err(OutputError::UnsafeTarget);
            }
            // Both effective and inherit-only grants matter. Read/execute access
            // cannot mutate the authorized tree. Existing read-only sharing is
            // preserved, including on newly inherited output; it is not a promise
            // of confidentiality. Generic read/execute have the same bounded
            // mapping for file objects; write, delete, ACL and unknown bits fail.
            // Temporary plaintext additionally excludes unrelated read grants.
            let trusted = unsafe { EqualSid(sid, user_sid) != 0 }
                || allowed
                    .iter()
                    .any(|known| unsafe { EqualSid(sid, known.as_ptr().cast_mut().cast()) != 0 });
            let read_only =
                FILE_GENERIC_READ | FILE_GENERIC_EXECUTE | GENERIC_READ | GENERIC_EXECUTE;
            let allowed_mask = if confidential { 0 } else { read_only };
            if !trusted && unsafe { (*entry).Mask } & !allowed_mask != 0 {
                return Err(OutputError::UnsafeTarget);
            }
        }
        Ok(())
    }
}
