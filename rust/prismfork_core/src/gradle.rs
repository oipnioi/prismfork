use std::panic::catch_unwind;

use serde::Serialize;

use crate::PfByteBuffer;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GradleSpecifier {
    pub group: String,
    pub artifact: String,
    pub version: String,
    pub classifier: String,
    pub ext: String,
}

impl GradleSpecifier {
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
        let (main, ext) = match trimmed.split_once('@') {
            Some((m, e)) => (m, if e.is_empty() { "jar" } else { e }),
            None => (trimmed, "jar"),
        };
        let parts: Vec<&str> = main.split(':').collect();
        if parts.len() < 3 || parts.len() > 4 {
            return None;
        }
        let group = parts[0].trim();
        let artifact = parts[1].trim();
        let version = parts[2].trim();
        let classifier = if parts.len() == 4 { parts[3].trim() } else { "" };
        if group.is_empty() || artifact.is_empty() || version.is_empty() {
            return None;
        }
        Some(Self {
            group: group.to_string(),
            artifact: artifact.to_string(),
            version: version.to_string(),
            classifier: classifier.to_string(),
            ext: ext.to_string(),
        })
    }

    pub fn serialize(&self) -> String {
        let mut out = format!("{}:{}:{}", self.group, self.artifact, self.version);
        if !self.classifier.is_empty() {
            out.push(':');
            out.push_str(&self.classifier);
        }
        if self.ext != "jar" && !self.ext.is_empty() {
            out.push('@');
            out.push_str(&self.ext);
        }
        out
    }

    pub fn get_file_name(&self) -> String {
        let mut name = format!("{}-{}", self.artifact, self.version);
        if !self.classifier.is_empty() {
            name.push('-');
            name.push_str(&self.classifier);
        }
        name.push('.');
        name.push_str(if self.ext.is_empty() { "jar" } else { &self.ext });
        name
    }

    pub fn to_path(&self) -> Option<String> {
        let has_traversal = |s: &str| {
            s.contains("..") || s.contains('/') || s.contains('\\') || s.contains('\0')
        };
        if self.group.split('.').any(has_traversal)
            || has_traversal(&self.artifact)
            || has_traversal(&self.version)
            || has_traversal(&self.classifier)
            || has_traversal(&self.ext)
        {
            return None;
        }
        let group_path = self.group.replace('.', "/");
        Some(format!(
            "{}/{}/{}/{}",
            group_path,
            self.artifact,
            self.version,
            self.get_file_name()
        ))
    }
}

#[no_mangle]
pub unsafe extern "C" fn pf_gradle_to_path(
    input: *const u8,
    len: usize,
    out: *mut PfByteBuffer,
) -> bool {
    if out.is_null() || (input.is_null() && len > 0) {
        return false;
    }
    let slice = if len == 0 { &[] } else { std::slice::from_raw_parts(input, len) };
    let res = catch_unwind(|| {
        let s = std::str::from_utf8(slice).ok()?;
        let spec = GradleSpecifier::parse(s)?;
        Some(spec.to_path()?.into_bytes())
    });
    match res {
        Ok(Some(bytes)) => {
            *out = PfByteBuffer::from_vec(bytes);
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_gradle_parse_and_path() {
        let spec = GradleSpecifier::parse("com.example:my-lib:1.2.3:natives-linux@zip").unwrap();
        assert_eq!(spec.serialize(), "com.example:my-lib:1.2.3:natives-linux@zip");
        assert_eq!(spec.get_file_name(), "my-lib-1.2.3-natives-linux.zip");
        assert_eq!(
            spec.to_path().unwrap(),
            "com/example/my-lib/1.2.3/my-lib-1.2.3-natives-linux.zip"
        );
    }

    #[test]
    fn test_gradle_rejects_traversal_and_invalid() {
        assert!(GradleSpecifier::parse("").is_none());
        assert!(GradleSpecifier::parse("only:two").is_none());
        let bad = GradleSpecifier::parse("com.example:../evil:1.0").unwrap();
        assert!(bad.to_path().is_none());
    }
}
