import XCTest
@testable import PolyPack

final class CredentialsTests: XCTestCase {
    private func assertPayloadError<T>(
        _ expression: @autoclosure () throws -> T,
        _ expected: PayloadError,
        file: StaticString = #filePath,
        line: UInt = #line
    ) {
        XCTAssertThrowsError(try expression(), file: file, line: line) { error in
            XCTAssertEqual(error as? PayloadError, expected, file: file, line: line)
        }
    }

    private func wechatPayload() throws -> String {
        try CredentialPayload.buildPayload(kind: .wechat, values: [
            "appid": .text("wx123"),
            "secret": .text("s3cr3t"),
            "private_key": .fileText("-----BEGIN PRIVATE KEY-----\nabc\n-----END PRIVATE KEY-----") // POLYPACK_TEST_FIXTURE
        ])
    }

    // MARK: - Profile names & kinds

    func testNormalizeProfileName() throws {
        XCTAssertEqual(try CredentialPayload.normalizeProfileName("  publish-wechat  "), "publish-wechat")
        XCTAssertEqual(try CredentialPayload.normalizeProfileName("a.b_c-1"), "a.b_c-1")
        XCTAssertEqual(try CredentialPayload.normalizeProfileName(String(repeating: "a", count: 64)).count, 64)
        for bad in ["", "   ", "vault-token", "polypack-probe", "has space", "slash/name", "中文", String(repeating: "a", count: 65), "tab\tname"] {
            assertPayloadError(try CredentialPayload.normalizeProfileName(bad), .invalidProfile)
        }
    }

    func testKindForProfileAndDefaults() {
        XCTAssertEqual(CredentialKind.allCases.count, 7)
        XCTAssertEqual(CredentialKind.wechat.defaultProfile, "publish-wechat")
        XCTAssertEqual(CredentialKind.alipay.defaultProfile, "publish-alipay")
        XCTAssertEqual(CredentialKind.douyin.defaultProfile, "publish-douyin")
        XCTAssertEqual(CredentialKind.trustRoot.defaultProfile, "plugin-trust-root")
        XCTAssertEqual(CredentialKind.harmonyOs.defaultProfile, "harmonyos-hap-sign")
        XCTAssertEqual(CredentialKind.androidKeystore.defaultProfile, "android-keystore")
        XCTAssertEqual(CredentialKind.gpgSigning.defaultProfile, "linux-repo-gpg")

        XCTAssertEqual(CredentialPayload.kindForProfile("publish-wechat"), .wechat)
        XCTAssertEqual(CredentialPayload.kindForProfile("publish-alipay"), .alipay)
        XCTAssertEqual(CredentialPayload.kindForProfile("publish-douyin"), .douyin)
        XCTAssertEqual(CredentialPayload.kindForProfile("plugin-trust-root"), .trustRoot)
        XCTAssertEqual(CredentialPayload.kindForProfile("harmonyos-hap-sign"), .harmonyOs)
        XCTAssertEqual(CredentialPayload.kindForProfile("linux-repo-gpg"), .gpgSigning)
        XCTAssertEqual(CredentialPayload.kindForProfile("netbsd-repo-gpg"), .gpgSigning)
        XCTAssertEqual(CredentialPayload.kindForProfile("windows-authenticode"), .androidKeystore)
        XCTAssertEqual(CredentialPayload.kindForProfile("my-trust-root"), .trustRoot)
        XCTAssertEqual(CredentialPayload.kindForProfile("acme-harmony"), .harmonyOs)
        XCTAssertEqual(CredentialPayload.kindForProfile("acme-gpg"), .gpgSigning)
        XCTAssertEqual(CredentialPayload.kindForProfile("acme-wechat"), .wechat)
        XCTAssertEqual(CredentialPayload.kindForProfile("acme-alipay"), .alipay)
        XCTAssertEqual(CredentialPayload.kindForProfile("acme-douyin"), .douyin)
        XCTAssertNil(CredentialPayload.kindForProfile("custom-profile"))
    }

    func testFieldSpecs() {
        XCTAssertEqual(CredentialFields.wechat.map { $0.key }, ["appid", "secret", "private_key"])
        XCTAssertEqual(CredentialFields.wechat.map { $0.source }, [.text, .secret, .fileText])
        XCTAssertEqual(CredentialFields.alipay.map { $0.required }, [true, true, false])
        XCTAssertEqual(CredentialFields.android.map { $0.key }, ["keystore", "store_password", "key_alias", "key_password"])
        XCTAssertEqual(CredentialFields.android.map { $0.required }, [true, true, false, false])
        XCTAssertEqual(CredentialFields.harmony.count, 6)
        XCTAssertEqual(CredentialFields.trust.count, 1)
        XCTAssertEqual(CredentialFields.douyin.first?.source, FieldSource.secret)
    }

    // MARK: - FieldValue & payload builders

    func testFieldValues() {
        XCTAssertTrue(FieldValue.text("  ").isBlank)
        XCTAssertTrue(FieldValue.fileText("\n").isBlank)
        XCTAssertTrue(FieldValue.fileBytes(Data()).isBlank)
        XCTAssertFalse(FieldValue.fileBytes(Data([1, 2, 3])).isBlank)
        XCTAssertEqual(FieldValue.fileBytes(Data([1, 2, 3])).jsonString, "AQID")
        XCTAssertEqual(FieldValue.text("literal").jsonString, "literal")
        XCTAssertEqual(FieldValue.fileText("pem").jsonString, "pem")
        for value in [FieldValue.text("top-secret"), FieldValue.fileBytes(Data([1])), FieldValue.fileText("x")] {
            XCTAssertFalse(value.redactedDescription.contains("top-secret"))
            XCTAssertFalse(value.redactedDescription.contains("pem"))
            XCTAssertTrue(value.redactedDescription.contains("<redacted>"))
        }
    }

    func testBuildAndInspectPayload() throws {
        let payload = try wechatPayload()
        let map = try CredentialPayload.decodePayload(payload)
        XCTAssertEqual(map["appid"]?.stringValue, "wx123")
        XCTAssertEqual(map["secret"]?.stringValue, "s3cr3t")
        XCTAssertEqual(Set(map.keys), ["appid", "secret", "private_key"])
        XCTAssertEqual(try CredentialPayload.payloadKind(profile: "publish-wechat", payload: payload), .wechat)
        XCTAssertEqual(try CredentialPayload.testReadPayload(profile: "publish-wechat", payload: payload), .wechat)

        let android = try CredentialPayload.buildPayload(kind: .androidKeystore, values: [
            "keystore": .fileBytes(Data([1, 2, 3])),
            "store_password": .text("pass"),
            "key_alias": .text("   "),
            "key_password": .text("kp")
        ])
        let androidMap = try CredentialPayload.decodePayload(android)
        XCTAssertEqual(androidMap["keystore"]?.stringValue, "AQID")
        XCTAssertNil(androidMap["key_alias"])
        XCTAssertEqual(androidMap["key_password"]?.stringValue, "kp")
        XCTAssertEqual(try CredentialPayload.payloadKind(profile: "android-keystore", payload: android), .androidKeystore)

        let alipay = try CredentialPayload.buildPayload(kind: .alipay, values: [
            "app_id": .text("2021001"),
            "private_key": .fileText("PEM"),
            "app_auth_token": .text("  ")
        ])
        let alipayMap = try CredentialPayload.decodePayload(alipay)
        XCTAssertNil(alipayMap["app_auth_token"])
        XCTAssertEqual(try CredentialPayload.payloadKind(profile: "custom-alipay-name", payload: alipay), .alipay)

        let harmony = try CredentialPayload.buildPayload(kind: .harmonyOs, values: [
            "keystore": .fileBytes(Data([9])),
            "store_password": .text("p"),
            "app_cert": .fileBytes(Data([8])),
            "profile": .fileBytes(Data([7]))
        ])
        XCTAssertEqual(try CredentialPayload.payloadKind(profile: "harmonyos-hap-sign", payload: harmony), .harmonyOs)
    }

    func testPayloadValidationErrors() throws {
        assertPayloadError(try CredentialPayload.buildPayload(kind: .douyin, values: [:]), .missing("access_token"))
        assertPayloadError(
            try CredentialPayload.buildPayload(kind: .douyin, values: ["access_token": .text("  ")]),
            .empty("access_token")
        )
        assertPayloadError(
            try CredentialPayload.buildPayload(kind: .androidKeystore, values: ["store_password": .text("x")]),
            .missing("keystore")
        )
        let badBytes = try CredentialPayload.encodeMap(["keystore": .string("!!!"), "store_password": .string("x")])
        assertPayloadError(
            try CredentialPayload.payloadKind(profile: "custom", payload: badBytes),
            .invalidBase64("keystore")
        )
        let wrongType = try CredentialPayload.encodeMap(["access_token": .number(5)])
        assertPayloadError(
            try CredentialPayload.payloadKind(profile: "anything", payload: wrongType),
            .invalidType("access_token")
        )
        assertPayloadError(
            try CredentialPayload.payloadKind(profile: "anything", payload: "%%% not base64 %%%"),
            .invalidJson
        )
        assertPayloadError(
            try CredentialPayload.payloadKind(profile: "anything", payload: Data("[1]".utf8).base64EncodedString()),
            .invalidJson
        )
        let unknown = try CredentialPayload.encodeMap(["foo": .string("bar")])
        assertPayloadError(
            try CredentialPayload.payloadKind(profile: "custom", payload: unknown),
            .unknownKind
        )
        assertPayloadError(
            try CredentialPayload.payloadKind(profile: "publish-alipay", payload: try wechatPayload()),
            .missing("app_id")
        )
        for error in [PayloadError.missing("f"), .empty("f"), .invalidBase64("f"), .invalidType("f"), .invalidJson, .invalidProfile, .unknownKind] {
            XCTAssertFalse(error.text(lang: "zh").isEmpty)
            XCTAssertFalse(error.text(lang: "en").isEmpty)
        }
    }

    func testUpdatePayloadMergesBlanksAndIgnoresUnknownFields() throws {
        let existing = try wechatPayload()
        let updated = try CredentialPayload.updatePayload(profile: "publish-wechat", existing: existing, changes: [
            "secret": .text("new-secret"),
            "appid": .text("   "),
            "keystore": .text("not-allowed-for-wechat")
        ])
        let map = try CredentialPayload.decodePayload(updated)
        XCTAssertEqual(map["secret"]?.stringValue, "new-secret")
        XCTAssertEqual(map["appid"]?.stringValue, "wx123")
        XCTAssertNil(map["keystore"])
        XCTAssertTrue(map["private_key"]?.stringValue?.contains("BEGIN PRIVATE KEY") ?? false)

        let customUpdate = try CredentialPayload.updatePayload(profile: "custom", existing: existing, changes: ["secret": .text("s2")])
        XCTAssertEqual(try CredentialPayload.decodePayload(customUpdate)["secret"]?.stringValue, "s2")
    }

    // MARK: - MemoryKeychain & CredentialProfiles

    func testMemoryKeychain() throws {
        let keychain = MemoryKeychain()
        XCTAssertEqual(keychain.probe(), .available)
        XCTAssertThrowsError(try keychain.get(account: "a")) { XCTAssertEqual($0 as? KeychainError, .notFound) }
        try keychain.set(account: "a", value: "1")
        try keychain.set(account: "a", value: "2")
        XCTAssertEqual(try keychain.get(account: "a"), "2")
        XCTAssertTrue(keychain.contains(account: "a"))
        XCTAssertEqual(keychain.accounts(), ["a"])
        try keychain.delete(account: "a")
        try keychain.delete(account: "a")
        XCTAssertFalse(keychain.contains(account: "a"))

        keychain.setUnavailable("locked")
        XCTAssertEqual(keychain.probe(), .unavailable("locked"))
        XCTAssertThrowsError(try keychain.get(account: "a")) { XCTAssertEqual($0 as? KeychainError, .unavailable("locked")) }
        XCTAssertThrowsError(try keychain.set(account: "a", value: "x")) { XCTAssertEqual($0 as? KeychainError, .unavailable("locked")) }
        keychain.setUnavailable(nil)
        keychain.setErrorOnGet("denied")
        XCTAssertThrowsError(try keychain.get(account: "a")) { XCTAssertEqual($0 as? KeychainError, .other("denied")) }
        keychain.setErrorOnGet(nil)
        XCTAssertEqual(keychain.probe(), .available)
    }

    func testTestReadAndInspectKeyring() throws {
        let keychain = MemoryKeychain()
        XCTAssertEqual(CredentialProfiles.testRead(backend: keychain, profile: "publish-wechat"), .failure(.notFound))
        XCTAssertEqual(CredentialProfiles.inspectKeyring(backend: keychain, profile: "publish-wechat", lang: "en"), .unconfigured)

        keychain.insert(account: "publish-wechat", value: try wechatPayload())
        XCTAssertEqual(CredentialProfiles.testRead(backend: keychain, profile: "publish-wechat"), .success(.wechat))
        XCTAssertEqual(CredentialProfiles.inspectKeyring(backend: keychain, profile: "publish-wechat", lang: "en"), .available)

        keychain.insert(account: "broken", value: "not-base64!")
        XCTAssertEqual(CredentialProfiles.testRead(backend: keychain, profile: "broken"), .failure(.payload(.invalidJson)))
        XCTAssertEqual(
            CredentialProfiles.inspectKeyring(backend: keychain, profile: "broken", lang: "en"),
            .unreadable(PayloadError.invalidJson.text(lang: "en"))
        )

        keychain.setUnavailable("keychain locked")
        XCTAssertEqual(CredentialProfiles.testRead(backend: keychain, profile: "publish-wechat"), .failure(.keyring("keychain locked")))
        XCTAssertEqual(CredentialProfiles.inspectKeyring(backend: keychain, profile: "publish-wechat", lang: "zh"), .unreadable("keychain locked"))
        keychain.setUnavailable(nil)

        keychain.setErrorOnGet("user denied")
        XCTAssertEqual(CredentialProfiles.testRead(backend: keychain, profile: "publish-wechat"), .failure(.keyring("user denied")))
        XCTAssertEqual(CredentialProfiles.inspectKeyring(backend: keychain, profile: "publish-wechat", lang: "en"), .unreadable("user denied"))
        keychain.setErrorOnGet(nil)

        XCTAssertFalse(CredentialProfiles.testReadOkText("zh").isEmpty)
        XCTAssertFalse(CredentialProfiles.testReadOkText("en").isEmpty)
        XCTAssertFalse(Keychain.errorText(.unavailable("x"), lang: "zh").isEmpty)
        XCTAssertFalse(Keychain.errorText(.notFound, lang: "en").isEmpty)
        XCTAssertFalse(Keychain.errorText(.other("x"), lang: "zh").isEmpty)
        XCTAssertFalse(TestReadError.notFound.text("en").isEmpty)
        XCTAssertFalse(TestReadError.keyring("r").text("zh").isEmpty)
        XCTAssertEqual(TestReadError.payload(.invalidJson).text("en"), PayloadError.invalidJson.text(lang: "en"))
    }

    func testStatusMergingAndRowStatus() {
        XCTAssertEqual(CredentialProfiles.mergeStatus(.available, .available), .available)
        XCTAssertEqual(CredentialProfiles.mergeStatus(.available, .unconfigured), .unconfigured)
        XCTAssertEqual(CredentialProfiles.mergeStatus(.unreadable("a"), .unconfigured), .unreadable("a"))
        XCTAssertEqual(CredentialProfiles.mergeStatus(.available, .unreadable("b")), .unreadable("b"))

        XCTAssertEqual(ProfileStatus.available.label("zh"), "可用")
        XCTAssertEqual(ProfileStatus.unconfigured.label("en"), "Not configured")
        XCTAssertEqual(ProfileStatus.unreadable("why").reason, "why")
        XCTAssertNil(ProfileStatus.available.reason)

        let keyringRow = ProfileRow(
            name: "linux-repo-gpg", builtin: true, saved: false, buildTargets: ["linux"],
            configRefs: [], publishEnv: nil, defaultKind: .gpgSigning
        )
        let env = EnvState(envOverrides: [:], vaultToken: false)
        XCTAssertEqual(CredentialProfiles.rowStatus(row: keyringRow, keyring: .available, env: env), .available)
        XCTAssertEqual(CredentialProfiles.rowStatus(row: keyringRow, keyring: .unconfigured, env: env), .unconfigured)
        XCTAssertEqual(CredentialProfiles.rowStatus(row: keyringRow, keyring: .unreadable("x"), env: env), .unreadable("x"))
        XCTAssertTrue(keyringRow.buildRequiresKeychain(.unconfigured))
        XCTAssertFalse(keyringRow.buildRequiresKeychain(.available))

        let appleRow = ProfileRow(
            name: "apple-codesign", builtin: true, saved: false, buildTargets: [],
            configRefs: [], publishEnv: nil, defaultKind: nil
        )
        XCTAssertTrue(appleRow.guidanceOnly)
        XCTAssertFalse(appleRow.keyringActions)
        XCTAssertEqual(CredentialProfiles.rowStatus(row: appleRow, keyring: .available, env: env), .unconfigured)
        XCTAssertFalse(appleRow.buildRequiresKeychain(.unconfigured))

        let envRefRow = ProfileRow(
            name: "ops-root", builtin: false, saved: false, buildTargets: [],
            configRefs: [ConfigRef(source: .env("OPS_TRUST_ROOT"))], publishEnv: nil, defaultKind: nil
        )
        XCTAssertEqual(CredentialProfiles.rowStatus(row: envRefRow, keyring: .unconfigured, env: env), .unconfigured)
        let envReady = EnvState(envOverrides: ["OPS_TRUST_ROOT": "abc"], vaultToken: false)
        XCTAssertEqual(CredentialProfiles.rowStatus(row: envRefRow, keyring: .unconfigured, env: envReady), .available)

        let vaultRow = ProfileRow(
            name: "vault-root", builtin: false, saved: false, buildTargets: [],
            configRefs: [ConfigRef(source: .vault)], publishEnv: nil, defaultKind: nil
        )
        let vaultReady = EnvState(envOverrides: ["VAULT_ADDR": "https://vault.example"], vaultToken: true)
        let vaultNoToken = EnvState(envOverrides: ["VAULT_ADDR": "https://vault.example"], vaultToken: false)
        XCTAssertEqual(CredentialProfiles.rowStatus(row: vaultRow, keyring: .unconfigured, env: vaultReady), .available)
        XCTAssertEqual(CredentialProfiles.rowStatus(row: vaultRow, keyring: .unconfigured, env: vaultNoToken), .unconfigured)
        XCTAssertEqual(envRefRow.referenceLabels("zh"), ["环境变量 OPS_TRUST_ROOT"])
        XCTAssertEqual(vaultRow.referenceLabels("en"), ["Vault"])
        XCTAssertEqual(keyringRow.referenceLabels("zh"), [])
    }

    func testParseTrustRootRefs() {
        let text = """
        [[plugins]]
        id = "acme.audit"
        trust_root = { name = "plugin-trust-root", source = "keyring" }
        trust_root = { name = "ops-root", source = { env = { variable = "OPS_TRUST_ROOT" } } }
        trust_root = { name = "vault-root", source = "vault" }
        trust_root = { name = "vault-token", source = "keyring" }
        trust_root = { name = "bad env", source = "keyring" }
        # trust_root = { name = "commented", source = "keyring" }
        not_trust_root = { name = "ignored", source = "keyring" }
        """
        let refs = CredentialProfiles.parseTrustRootRefs(text)
        XCTAssertEqual(refs.count, 3)
        XCTAssertEqual(refs[0].name, "plugin-trust-root")
        XCTAssertEqual(refs[0].source, .keyring)
        XCTAssertEqual(refs[1].name, "ops-root")
        XCTAssertEqual(refs[1].source, .env("OPS_TRUST_ROOT"))
        XCTAssertEqual(refs[2].name, "vault-root")
        XCTAssertEqual(refs[2].source, .vault)
        XCTAssertEqual(RefSource.keyring.label("zh"), "系统钥匙串")
        XCTAssertEqual(RefSource.keyring.label("en"), "System keychain")
        XCTAssertEqual(RefSource.vault.label("zh"), "Vault")
        XCTAssertEqual(RefSource.env("OPS_TRUST_ROOT").label("en"), "Environment variable OPS_TRUST_ROOT")
    }

    func testCollectProfiles() throws {
        let configText = """
        [[plugins]]
        id = "acme.audit"
        trust_root = { name = "plugin-trust-root", source = "keyring" }
        trust_root = { name = "ops-root", source = { env = { variable = "OPS_TRUST_ROOT" } } }
        """
        let saved = ["my-profile", "bad name", "vault-token", "my-profile"]
        let rows = CredentialProfiles.collectProfiles(declaredTargets: ["linux", "web"], configText: configText, saved: saved)
        let baseCount = CredentialCatalog.builtinSigningProfiles.count + 1 + CredentialCatalog.publishProfiles.count
        XCTAssertEqual(rows.count, baseCount + 2)
        XCTAssertEqual(Set(rows.map { $0.name }).count, rows.count)

        let linux = try XCTUnwrap(rows.first { $0.name == "linux-repo-gpg" })
        XCTAssertTrue(linux.builtin)
        XCTAssertFalse(linux.saved)
        XCTAssertEqual(linux.buildTargets, ["linux"])
        XCTAssertEqual(linux.defaultKind, .gpgSigning)
        XCTAssertNil(linux.publishEnv)

        let trust = try XCTUnwrap(rows.first { $0.name == "plugin-trust-root" })
        XCTAssertTrue(trust.builtin)
        XCTAssertEqual(trust.configRefs, [ConfigRef(source: .keyring)])

        let ops = try XCTUnwrap(rows.first { $0.name == "ops-root" })
        XCTAssertFalse(ops.builtin)
        XCTAssertFalse(ops.saved)
        XCTAssertEqual(ops.configRefs, [ConfigRef(source: .env("OPS_TRUST_ROOT"))])
        XCTAssertNil(ops.defaultKind)

        let mine = try XCTUnwrap(rows.first { $0.name == "my-profile" })
        XCTAssertFalse(mine.builtin)
        XCTAssertTrue(mine.saved)
        XCTAssertTrue(mine.keyringActions)
        XCTAssertTrue(mine.configRefs.isEmpty)

        let wechat = try XCTUnwrap(rows.first { $0.name == "publish-wechat" })
        XCTAssertEqual(wechat.publishEnv, "POLYPACK_WECHAT_CRED")
        XCTAssertEqual(wechat.defaultKind, .wechat)
        XCTAssertTrue(wechat.isPublish)

        XCTAssertNil(rows.first { $0.name == "bad name" })
        XCTAssertNil(rows.first { $0.name == "vault-token" })

        let allDeclared = CredentialProfiles.collectProfiles(declaredTargets: [], configText: nil, saved: [])
        let allLinux = try XCTUnwrap(allDeclared.first { $0.name == "linux-repo-gpg" })
        XCTAssertEqual(allLinux.buildTargets, ["linux", "ubuntu", "fedora", "mint"])
        let onlyLinux = CredentialProfiles.collectProfiles(declaredTargets: ["linux"], configText: nil, saved: [])
        XCTAssertEqual(onlyLinux.first { $0.name == "linux-repo-gpg" }?.buildTargets, ["linux"])
        XCTAssertEqual(CredentialCatalog.profilesFor(target: "android"), ["android-keystore"])
        XCTAssertEqual(CredentialCatalog.profilesFor(target: "web"), [])
        XCTAssertTrue(CredentialCatalog.notaryCommand.contains("notarytool"))
    }

    func testEnvStateFiltersSecrets() {
        let state = EnvState(
            envOverrides: [
                "VAULT_ADDR": " https://vault.example ",
                "VAULT_TOKEN": "should-be-dropped",
                "OPS_TRUST_ROOT": "   ",
                "PATH": "/evil"
            ],
            vaultToken: true
        )
        XCTAssertNil(state.envOverrides["VAULT_TOKEN"])
        XCTAssertNil(state.envOverrides["PATH"])
        XCTAssertEqual(state.vaultAddr, "https://vault.example")
        XCTAssertNil(state.vaultCacert)
        XCTAssertNil(state.envValue("OPS_TRUST_ROOT"))
        XCTAssertTrue(state.vaultConfigured)
        let noToken = EnvState(envOverrides: ["VAULT_ADDR": "https://v"], vaultToken: false)
        XCTAssertFalse(noToken.vaultConfigured)
        let noAddr = EnvState(envOverrides: ["VAULT_CACERT": "/ca.pem"], vaultToken: true)
        XCTAssertFalse(noAddr.vaultConfigured)
        XCTAssertEqual(noAddr.vaultCacert, "/ca.pem")
    }
}
