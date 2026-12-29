//! 凭据类型与字段表（向导表单 + 载荷构造共用）。

/// 支持的凭据类型（决定字段表与载荷 JSON 形状）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CredentialKind {
    AndroidKeystore,
    HarmonyOs,
    GpgSigning,
    TrustRoot,
    Wechat,
    Alipay,
    Douyin,
}

impl CredentialKind {
    pub const ALL: [CredentialKind; 7] = [
        CredentialKind::AndroidKeystore,
        CredentialKind::HarmonyOs,
        CredentialKind::GpgSigning,
        CredentialKind::TrustRoot,
        CredentialKind::Wechat,
        CredentialKind::Alipay,
        CredentialKind::Douyin,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::AndroidKeystore => "android-keystore",
            Self::HarmonyOs => "harmonyos",
            Self::GpgSigning => "gpg-signing",
            Self::TrustRoot => "trust-root",
            Self::Wechat => "wechat",
            Self::Alipay => "alipay",
            Self::Douyin => "douyin",
        }
    }

    pub fn zh(self) -> &'static str {
        match self {
            Self::AndroidKeystore => "Android / 通用签名密钥库",
            Self::HarmonyOs => "HarmonyOS HAP 签名",
            Self::GpgSigning => "GPG 仓库 / 插件签名密钥",
            Self::TrustRoot => "插件信任根公钥",
            Self::Wechat => "微信小程序发布凭据",
            Self::Alipay => "支付宝小程序发布凭据",
            Self::Douyin => "抖音小程序发布凭据",
        }
    }

    pub fn en(self) -> &'static str {
        match self {
            Self::AndroidKeystore => "Android / generic signing keystore",
            Self::HarmonyOs => "HarmonyOS HAP signing",
            Self::GpgSigning => "GPG repo / plugin signing key",
            Self::TrustRoot => "Plugin trust root public key",
            Self::Wechat => "WeChat mini program publish",
            Self::Alipay => "Alipay mini program publish",
            Self::Douyin => "Douyin mini program publish",
        }
    }

    pub fn label(self, lang: &str) -> &'static str {
        if lang == "zh" { self.zh() } else { self.en() }
    }

    pub fn default_profile(self) -> &'static str {
        match self {
            Self::AndroidKeystore => "android-keystore",
            Self::HarmonyOs => "harmonyos-hap-sign",
            Self::GpgSigning => "linux-repo-gpg",
            Self::TrustRoot => "plugin-trust-root",
            Self::Wechat => "publish-wechat",
            Self::Alipay => "publish-alipay",
            Self::Douyin => "publish-douyin",
        }
    }
}

/// 字段在界面上的输入方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldSource {
    Text,
    Secret,
    FileBase64,
    FileText,
}

/// 单个字段定义。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldSpec {
    pub key: &'static str,
    pub zh: &'static str,
    pub en: &'static str,
    pub source: FieldSource,
    pub required: bool,
}

impl FieldSpec {
    pub fn label(&self, lang: &str) -> &'static str {
        if lang == "zh" { self.zh } else { self.en }
    }
}

const ANDROID_FIELDS: &[FieldSpec] = &[
    FieldSpec {
        key: "keystore",
        zh: "密钥库文件（PKCS12 / JKS）",
        en: "Keystore file (PKCS12 / JKS)",
        source: FieldSource::FileBase64,
        required: true,
    },
    FieldSpec {
        key: "store_password",
        zh: "密钥库口令",
        en: "Keystore password",
        source: FieldSource::Secret,
        required: true,
    },
    FieldSpec {
        key: "key_alias",
        zh: "密钥别名（可留空）",
        en: "Key alias (optional)",
        source: FieldSource::Text,
        required: false,
    },
    FieldSpec {
        key: "key_password",
        zh: "密钥口令（可留空，回退密钥库口令）",
        en: "Key password (optional, defaults to store password)",
        source: FieldSource::Secret,
        required: false,
    },
];

const HARMONY_FIELDS: &[FieldSpec] = &[
    FieldSpec {
        key: "keystore",
        zh: "密钥库文件（PKCS12 / JKS）",
        en: "Keystore file (PKCS12 / JKS)",
        source: FieldSource::FileBase64,
        required: true,
    },
    FieldSpec {
        key: "store_password",
        zh: "密钥库口令",
        en: "Keystore password",
        source: FieldSource::Secret,
        required: true,
    },
    FieldSpec {
        key: "app_cert",
        zh: "应用证书链文件（PEM）",
        en: "App certificate chain file (PEM)",
        source: FieldSource::FileBase64,
        required: true,
    },
    FieldSpec {
        key: "profile",
        zh: "已签名 Profile 文件（p7b）",
        en: "Signed profile file (p7b)",
        source: FieldSource::FileBase64,
        required: true,
    },
    FieldSpec {
        key: "key_alias",
        zh: "密钥别名（可留空）",
        en: "Key alias (optional)",
        source: FieldSource::Text,
        required: false,
    },
    FieldSpec {
        key: "key_password",
        zh: "密钥口令（可留空，回退密钥库口令）",
        en: "Key password (optional, defaults to store password)",
        source: FieldSource::Secret,
        required: false,
    },
];

const GPG_FIELDS: &[FieldSpec] = &[
    FieldSpec {
        key: "keystore",
        zh: "私钥导出文件（gpg --export-secret-keys）",
        en: "Exported secret key file (gpg --export-secret-keys)",
        source: FieldSource::FileBase64,
        required: true,
    },
    FieldSpec {
        key: "store_password",
        zh: "私钥口令",
        en: "Key passphrase",
        source: FieldSource::Secret,
        required: true,
    },
    FieldSpec {
        key: "key_alias",
        zh: "指纹 / UID（可留空）",
        en: "Fingerprint / UID (optional)",
        source: FieldSource::Text,
        required: false,
    },
];

const TRUST_FIELDS: &[FieldSpec] = &[FieldSpec {
    key: "public_key",
    zh: "信任根公钥文件（ASCII-armor 或二进制）",
    en: "Trust root public key file (ASCII-armor or binary)",
    source: FieldSource::FileBase64,
    required: true,
}];

const WECHAT_FIELDS: &[FieldSpec] = &[
    FieldSpec {
        key: "appid",
        zh: "AppID",
        en: "AppID",
        source: FieldSource::Text,
        required: true,
    },
    FieldSpec {
        key: "secret",
        zh: "AppSecret",
        en: "AppSecret",
        source: FieldSource::Secret,
        required: true,
    },
    FieldSpec {
        key: "private_key",
        zh: "代码上传私钥文件（PEM）",
        en: "Code upload private key file (PEM)",
        source: FieldSource::FileText,
        required: true,
    },
];

const ALIPAY_FIELDS: &[FieldSpec] = &[
    FieldSpec {
        key: "app_id",
        zh: "AppID",
        en: "AppID",
        source: FieldSource::Text,
        required: true,
    },
    FieldSpec {
        key: "private_key",
        zh: "应用私钥文件（PEM RSA2）",
        en: "App private key file (PEM RSA2)",
        source: FieldSource::FileText,
        required: true,
    },
    FieldSpec {
        key: "app_auth_token",
        zh: "AppAuthToken（可留空）",
        en: "AppAuthToken (optional)",
        source: FieldSource::Secret,
        required: false,
    },
];

const DOUYIN_FIELDS: &[FieldSpec] = &[FieldSpec {
    key: "access_token",
    zh: "AccessToken",
    en: "AccessToken",
    source: FieldSource::Secret,
    required: true,
}];

pub fn fields(kind: CredentialKind) -> &'static [FieldSpec] {
    match kind {
        CredentialKind::AndroidKeystore => ANDROID_FIELDS,
        CredentialKind::HarmonyOs => HARMONY_FIELDS,
        CredentialKind::GpgSigning => GPG_FIELDS,
        CredentialKind::TrustRoot => TRUST_FIELDS,
        CredentialKind::Wechat => WECHAT_FIELDS,
        CredentialKind::Alipay => ALIPAY_FIELDS,
        CredentialKind::Douyin => DOUYIN_FIELDS,
    }
}
