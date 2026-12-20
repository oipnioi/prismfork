use serde::Serialize;

use crate::PfByteBuffer;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GradleSpecifier {
    pub group: String,
    pub artifact: String,
    pub version: String,
    pub classifier: String,
    pub extension: Option<String>,
}

impl GradleSpecifier {
    /// Matches launcher/minecraft/GradleSpecifier.h pattern:
    /// `([^:@]+):([^:@]+):([^:@]+)(?::([^:@]+))?(?:@([^:@]+))?`
    pub fn parse(raw: &str) -> Option<Self> {
        if raw.is_empty() {
            return None;
        }
        let (main, extension) = match raw.split_once('@') {
            Some((m, e)) => {
                if e.is_empty() || e.contains('@') || e.contains(':') {
                    return None;
                }
                (m, Some(e.to_string()))
            }
            None => (raw, None),
        };
        let parts: Vec<&str> = main.split(':').collect();
        if parts.len() < 3 || parts.len() > 4 {
            return None;
        }
        let group = parts[0];
        let artifact = parts[1];
        let version = parts[2];
        let classifier = if parts.len() == 4 { parts[3] } else { "" };
        if group.is_empty() || artifact.is_empty() || version.is_empty() || (parts.len() == 4 && classifier.is_empty()) {
            return None;
        }
        Some(Self {
            group: group.to_string(),
            artifact: artifact.to_string(),
            version: version.to_string(),
            classifier: classifier.to_string(),
            extension,
        })
    }

    pub fn serialize(&self) -> String {
        let mut out = format!("{}:{}:{}", self.group, self.artifact, self.version);
        if !self.classifier.is_empty() {
            out.push(':');
            out.push_str(&self.classifier);
        }
        if let Some(ext) = &self.extension {
            out.push('@');
            out.push_str(ext);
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
        name.push_str(self.extension.as_deref().unwrap_or("jar"));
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
            || self.extension.as_deref().is_some_and(has_traversal)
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
pub unsafe extern "C" fn pf_gradle_parse(
    input: *const u8,
    len: usize,
    out: *mut PfByteBuffer,
) -> bool {
    if out.is_null() || (input.is_null() && len > 0) {
        return false;
    }
    crate::catch_ffi(|| {
        let slice = if len == 0 { &[] } else { std::slice::from_raw_parts(input, len) };
        let Ok(s) = std::str::from_utf8(slice) else {
            return false;
        };
        let Some(spec) = GradleSpecifier::parse(s) else {
            return false;
        };
        let Ok(bytes) = serde_json::to_vec(&spec) else {
            return false;
        };
        *out = PfByteBuffer::from_vec(bytes);
        true
    })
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
    crate::catch_ffi(|| {
        let slice = if len == 0 { &[] } else { std::slice::from_raw_parts(input, len) };
        let Ok(s) = std::str::from_utf8(slice) else {
            return false;
        };
        let Some(spec) = GradleSpecifier::parse(s) else {
            return false;
        };
        let Some(path) = spec.to_path() else {
            return false;
        };
        *out = PfByteBuffer::from_vec(path.into_bytes());
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_gradle_parse_and_path() {
        for raw in [
            "org.gradle.test.classifiers:service:1.0",
            "org.gradle.test.classifiers:service:1.0:jdk15",
            "org.gradle.test.classifiers:service:1.0@jar",
            "org.gradle.test.classifiers:service:1.0:jdk15@jar",
            "org.gradle.test.classifiers:service:1.0:jdk15@jar.pack.xz",
        ] {
            assert_eq!(GradleSpecifier::parse(raw).unwrap().serialize(), raw);
        }
        assert_eq!(
            GradleSpecifier::parse("id.software:doom:1.666:demons@wad").unwrap().to_path().unwrap(),
            "id/software/doom/1.666/doom-1.666-demons.wad"
        );
    }

    #[test]
    fn test_gradle_rejects_traversal_and_invalid() {
        assert!(GradleSpecifier::parse("").is_none());
        assert!(GradleSpecifier::parse("herp.derp:artifact").is_none());
        assert!(GradleSpecifier::parse("org:gradle.test:class:::ifiers:service:1.0::").is_none());
        assert!(GradleSpecifier::parse("a:b:1.0@").is_none());
        assert!(GradleSpecifier::parse("a:b:1.0@x@y").is_none());
        assert!(GradleSpecifier::parse("a:b:1.0:").is_none());
        let bad = GradleSpecifier::parse("com.example:../evil:1.0").unwrap();
        assert!(bad.to_path().is_none());
    }
}
