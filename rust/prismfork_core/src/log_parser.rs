use serde::Serialize;

use crate::{catch_ffi, PfByteBuffer};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Log4jEvent {
    pub logger: String,
    pub timestamp: i64,
    pub level: String,
    pub thread: String,
    pub message: String,
}

fn extract_attr<'a>(attrs: &'a str, name: &str) -> Option<&'a str> {
    let needle = format!("{name}=\"");
    let start = attrs.find(&needle)? + needle.len();
    let end = attrs[start..].find('"')?;
    Some(&attrs[start..start + end])
}

pub fn parse_log4j_event(xml: &str) -> Option<Log4jEvent> {
    let start = xml.find("<log4j:Event")?;
    let tag_end_rel = xml[start..].find('>')?;
    let attrs = &xml[start..start + tag_end_rel];

    let logger = extract_attr(attrs, "logger")?.to_string();
    let timestamp = extract_attr(attrs, "timestamp")?.parse::<i64>().ok()?;
    let level = extract_attr(attrs, "level").unwrap_or("INFO").to_string();
    let thread = extract_attr(attrs, "thread").unwrap_or("").to_string();

    let body = &xml[start + tag_end_rel + 1..];
    let message = if let Some(ms) = body.find("<log4j:Message>") {
        let m_after = &body[ms + "<log4j:Message>".len()..];
        let me = m_after.find("</log4j:Message>")?;
        let inner = &m_after[..me];
        if let Some(cs) = inner.find("<![CDATA[") {
            let c_after = &inner[cs + "<![CDATA[".len()..];
            let ce = c_after.find("]]>")?;
            c_after[..ce].to_string()
        } else {
            inner.to_string()
        }
    } else {
        String::new()
    };

    Some(Log4jEvent {
        logger,
        timestamp,
        level,
        thread,
        message,
    })
}

#[no_mangle]
pub unsafe extern "C" fn pf_log_parse_event(
    input: *const u8,
    len: usize,
    out: *mut PfByteBuffer,
) -> bool {
    catch_ffi(|| {
        if out.is_null() || (input.is_null() && len > 0) {
            return false;
        }
        let slice = if len == 0 { &[] } else { std::slice::from_raw_parts(input, len) };
        let Ok(s) = std::str::from_utf8(slice) else { return false };
        let Some(ev) = parse_log4j_event(s) else { return false };
        let Ok(bytes) = serde_json::to_vec(&ev) else { return false };
        *out = PfByteBuffer::from_vec(bytes);
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_valid_log4j_event() {
        let xml = r#"<log4j:Event logger="net.minecraft.client.Minecraft" timestamp="1700000000000" level="INFO" thread="Render thread"><log4j:Message><![CDATA[Hello world]]></log4j:Message></log4j:Event>"#;
        let ev = parse_log4j_event(xml).unwrap();
        assert_eq!(ev.logger, "net.minecraft.client.Minecraft");
        assert_eq!(ev.timestamp, 1700000000000);
        assert_eq!(ev.level, "INFO");
        assert_eq!(ev.message, "Hello world");
    }

    #[test]
    fn test_rejects_missing_required_attrs_and_malformed() {
        assert!(parse_log4j_event(r#"<log4j:Event level="INFO"></log4j:Event>"#).is_none());
        assert!(parse_log4j_event(r#"<log4j:Event logger="a" timestamp="notnum">"#).is_none());
        assert!(parse_log4j_event("not xml at all").is_none());
    }
}
