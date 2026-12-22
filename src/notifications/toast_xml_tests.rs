use super::*;

#[test]
fn parses_chrome_youtube_hero_logo_and_actions() {
    let xml = r#"
    <toast launch="https://www.youtube.com/watch?v=abc">
      <visual>
        <binding template="ToastGeneric">
          <image placement="hero" src="https://i.ytimg.com/vi/abc/hqdefault.jpg?a=1&amp;b=2"/>
          <image placement="appLogoOverride" src="file:///C:/Users/Test/logo.png"/>
          <text>New Upload &amp; Live Q&amp;A</text>
          <text>Watch at https://www.youtube.com/watch?v=abc, don&apos;t miss it!</text>
          <text placement="attribution">www.youtube.com</text>
        </binding>
      </visual>
      <actions>
        <action content="Reply" arguments="action=reply&amp;id=42" activationType="foreground"/>
        <action content="Mark Read" arguments="read" activationType="background"/>
        <action content="Snooze" arguments="snooze" activationType="background"/>
        <action content="Open URL" arguments="https://www.youtube.com/watch?v=abc" activationType="protocol"/>
      </actions>
    </toast>"#;
    let p = parse_toast_xml(xml);
    assert_eq!(p.hero_uri.as_deref(), Some("https://i.ytimg.com/vi/abc/hqdefault.jpg?a=1&b=2"));
    assert_eq!(p.logo_uri.as_deref(), Some("file:///C:/Users/Test/logo.png"));
    assert_eq!(p.actions.len(), 4);
    assert_eq!(p.actions[0].content, "Reply");
    assert_eq!(p.actions[0].arguments, "action=reply&id=42");
    assert_eq!(p.actions[1].content, "Mark Read");
    assert_eq!(p.actions[2].content, "Snooze");
    assert_eq!(p.actions[3].activation_type, "protocol");
    assert_eq!(p.urls, vec!["https://www.youtube.com/watch?v=abc", "https://www.youtube.com"]);
}

#[test]
fn unescapes_entities_single_pass() {
    assert_eq!(unescape_xml("&amp;lt;tag&amp;gt; &quot;hi&quot; &apos;ok&apos; &#65;&#x21;"), "&lt;tag&gt; \"hi\" 'ok' A!");
    assert_eq!(unescape_xml("<a & b>"), "<a & b>");
}

#[test]
fn extracts_urls_and_bare_domains_without_false_positives() {
    let got = extract_urls("From app.focusday.ai: see https://example.com/path?x=1. Email a@b.com v1.2.3 img.png www.youtube.com");
    assert_eq!(got, vec!["https://app.focusday.ai", "https://example.com/path?x=1", "https://www.youtube.com"]);
}

#[test]
fn sanitizes_open_urls() {
    assert_eq!(sanitize_open_url("app.focusday.ai").as_deref(), Some("https://app.focusday.ai"));
    assert_eq!(sanitize_open_url("http://example.com/a").as_deref(), Some("http://example.com/a"));
    assert_eq!(sanitize_open_url("javascript:alert(1)"), None);
    assert_eq!(sanitize_open_url("file:///C:/Windows/System32/cmd.exe"), None);
    assert_eq!(sanitize_open_url("ms-settings:notifications"), None);
}

#[test]
fn default_actions_adapt_to_app_and_url() {
    assert_eq!(build_default_actions("Google Chrome", "Punch out", "Check app.focusday.ai", ""), vec!["Open", "Open URL", "Snooze", "Dismiss"]);
    assert_eq!(build_default_actions("Microsoft Teams", "Anna", "Hello!", ""), vec!["Open", "Reply", "Mark Read", "Dismiss"]);
    assert_eq!(build_default_actions("", "System", "Done", ""), vec!["Snooze", "Mark Read", "Dismiss"]);
}
