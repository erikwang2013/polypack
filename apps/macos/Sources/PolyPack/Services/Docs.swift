import Foundation

/// Repository links and honest update guidance shared with the other clients.
enum Docs {
    static let repoURL = "https://github.com/erikwang2013/polypack"
    static let releasesURL = "https://github.com/erikwang2013/polypack/releases"

    struct DocLink: Identifiable, Equatable {
        let key: String
        let zh: String
        let en: String
        let url: String
        var id: String { key }
        func label(lang: String) -> String { lang == "zh" ? zh : en }
    }

    /// Documents that exist in the repository (README / INSTALL / GUI / OTA / license / issues).
    static let links: [DocLink] = [
        DocLink(key: "about.docs_readme", zh: "README", en: "README", url: "https://github.com/erikwang2013/polypack/blob/main/README.md"),
        DocLink(key: "about.docs_install", zh: "安装指南", en: "Install guide", url: "https://github.com/erikwang2013/polypack/blob/main/docs/INSTALL.md"),
        DocLink(key: "about.docs_gui", zh: "桌面客户端文档", en: "Desktop app guide", url: "https://github.com/erikwang2013/polypack/blob/main/docs/GUI.md"),
        DocLink(key: "about.docs_ota", zh: "OTA 更新清单文档", en: "OTA manifest docs", url: "https://github.com/erikwang2013/polypack/blob/main/docs/OTA.md"),
        DocLink(key: "about.license", zh: "许可协议", en: "License", url: "https://github.com/erikwang2013/polypack/blob/main/LICENSE"),
        DocLink(key: "about.issues", zh: "问题反馈", en: "Report an issue", url: "https://github.com/erikwang2013/polypack/issues")
    ]

    static let otaDistinctionZh = "注意：这里的「应用更新」指桌面客户端本身；发布页上的「OTA 更新清单」是给已安装业务应用推送更新的签名清单，两者不是同一件事。"
    static let otaDistinctionEn = "Note: \"App update\" here means this desktop client itself; the \"OTA update manifest\" on the releases page is a signed manifest for pushing updates to installed apps — they are unrelated."
}
