fn hex(character: u8) -> Option<u8> {
    match character {
        b'0'..=b'9' => Some(character - b'0'),
        b'a'..=b'f' => Some(character - b'a' + 10),
        b'A'..=b'F' => Some(character - b'A' + 10),
        _ => None,
    }
}

pub(crate) fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%'
            && index + 2 < bytes.len()
            && let (Some(high), Some(low)) = (hex(bytes[index + 1]), hex(bytes[index + 2]))
        {
            output.push(high * 16 + low);
            index += 3;
            continue;
        }
        output.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&output).into_owned()
}

/// Derive a file name from a URL's last path segment.
pub(crate) fn url_filename(url: &str) -> String {
    let without_query = url.split(['?', '#']).next().unwrap_or(url);
    let last = without_query
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("");
    let decoded = percent_decode(last);
    if decoded.trim().is_empty() {
        "download".into()
    } else {
        decoded
    }
}

/// Pull a filename out of a Content-Disposition header value.
pub(crate) fn cd_filename(content_disposition: &str) -> Option<String> {
    // filename*=UTF-8''name (RFC 5987) takes precedence over filename="name".
    if let Some(position) = content_disposition.find("filename*=") {
        let value = &content_disposition[position + 10..];
        let value = value.split(';').next().unwrap_or(value).trim();
        let value = value.splitn(2, "''").last().unwrap_or(value);
        let decoded = percent_decode(value.trim_matches('"'));
        if !decoded.trim().is_empty() {
            return Some(decoded);
        }
    }
    if let Some(position) = content_disposition.find("filename=") {
        let value = &content_disposition[position + 9..];
        let value = value
            .split(';')
            .next()
            .unwrap_or(value)
            .trim()
            .trim_matches('"');
        if !value.trim().is_empty() {
            return Some(percent_decode(value));
        }
    }
    None
}

/// Map a media content type to a file extension.
pub(crate) fn ext_for_ctype(content_type: &str) -> Option<&'static str> {
    Some(match content_type.split(';').next().unwrap_or("").trim() {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/avif" => "avif",
        "image/bmp" => "bmp",
        "image/svg+xml" => "svg",
        "image/tiff" => "tiff",
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        "video/x-matroska" => "mkv",
        "video/quicktime" => "mov",
        "video/mpeg" => "mpeg",
        "video/x-msvideo" => "avi",
        "video/x-flv" => "flv",
        "video/3gpp" => "3gp",
        "audio/mpeg" => "mp3",
        "audio/mp4" => "m4a",
        "audio/aac" => "aac",
        "audio/ogg" => "ogg",
        "audio/wav" | "audio/x-wav" => "wav",
        "audio/flac" | "audio/x-flac" => "flac",
        "audio/opus" => "opus",
        "audio/webm" => "weba",
        "application/pdf" => "pdf",
        "application/zip" | "application/x-zip" | "application/x-zip-compressed" => "zip",
        _ => return None,
    })
}

/// Give an extensionless direct file the extension implied by its content type.
pub(crate) fn filename_with_ext(url: &str, content_type: Option<&str>) -> String {
    let name = url_filename(url);
    if std::path::Path::new(&name).extension().is_none()
        && let Some(extension) = content_type.and_then(ext_for_ctype)
    {
        return format!("{name}.{extension}");
    }
    name
}

pub(crate) fn host_of(url: &str) -> String {
    reqwest::Url::parse(url)
        .ok()
        .and_then(|parsed| parsed.host_str().map(str::to_string))
        .unwrap_or_default()
}
