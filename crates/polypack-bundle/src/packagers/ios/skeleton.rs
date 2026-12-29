//! Xcode 工程骨架文本生成：pbxproj / scheme / Info.plist / Swift 入口 / ExportOptions。

use super::*;

/// 骨架脚本集：pbxproj + 共享 scheme + Info.plist + App.swift。
pub(crate) fn skeleton_scripts(
    inputs: &BundleInputs,
    ios: &IosInputs,
    project: &Path,
    platform: &ApplePlatform,
) -> Result<Vec<ScriptFile>, BundleError> {
    let lib = ios
        .lib_name
        .as_deref()
        .filter(|name| !name.is_empty())
        .ok_or(BundleError::MissingInput {
            packager: IOS,
            field: "ios.lib_name",
        })?;
    let source_dir = skeleton_root(inputs, platform).join(&inputs.product.name);
    Ok(vec![
        ScriptFile {
            path: project.join("project.pbxproj"),
            contents: skeleton_pbxproj(
                &inputs.product,
                lib,
                &swift::xcframework_path(inputs),
                &swift::bindings_dir(inputs).join(format!("{lib}.swift")),
                platform,
            ),
        },
        ScriptFile {
            path: project
                .join("xcshareddata/xcschemes")
                .join(format!("{}.xcscheme", inputs.product.name)),
            contents: skeleton_scheme(&inputs.product),
        },
        ScriptFile {
            path: source_dir.join("Info.plist"),
            contents: skeleton_info_plist(&inputs.product, platform),
        },
        ScriptFile {
            path: source_dir.join("App.swift"),
            contents: skeleton_app_swift(&inputs.product),
        },
    ])
}

/// 最小 `project.pbxproj`（单 app target；链接 XCFramework + Swift 绑定进 Sources）。
///
/// XCFramework 由构造保证在 `<out>/`，故 `../<产品名>.xcframework`（相对 SRCROOT =
/// `<out>/<目标 id>-skeleton`）恒成立；Swift 绑定则随 `IosInputs.bindings_dir` 走，**未必在
/// `<out>` 下**（CLI 流落在 `<工程根>/bridge/swift`），故按绝对路径引用——写死相对路径会
/// 让 `xcodebuild archive` 报「Build input file cannot be found」退出 65（dispatch
/// 38693729015 实证：打包器直调绿、CLI 腿红，差异仅此）。
pub fn skeleton_pbxproj(
    product: &ProductInfo,
    lib_name: &str,
    xcframework: &Path,
    swift_binding: &Path,
    platform: &ApplePlatform,
) -> String {
    let name = &product.name;
    let xcframework_ref = format!(
        "../{}",
        xcframework
            .file_name()
            .map(|file| file.to_string_lossy().into_owned())
            .unwrap_or_else(|| format!("{name}.xcframework"))
    );
    format!(
        r#"// !$*UTF8*$!
{{
	archiveVersion = 1;
	classes = {{
	}};
	objectVersion = 56;
	objects = {{

/* Begin PBXBuildFile section */
		C0DE0000000000000000B001 /* App.swift in Sources */ = {{isa = PBXBuildFile; fileRef = C0DE0000000000000000F001 /* App.swift */; }};
		C0DE0000000000000000B002 /* {lib_name}.swift in Sources */ = {{isa = PBXBuildFile; fileRef = C0DE0000000000000000F004 /* {lib_name}.swift */; }};
		C0DE0000000000000000B003 /* {name}.xcframework in Frameworks */ = {{isa = PBXBuildFile; fileRef = C0DE0000000000000000F005 /* {name}.xcframework */; }};
/* End PBXBuildFile section */

/* Begin PBXFileReference section */
		C0DE0000000000000000F001 /* App.swift */ = {{isa = PBXFileReference; lastKnownFileType = sourcecode.swift; path = App.swift; sourceTree = "<group>"; }};
		C0DE0000000000000000F002 /* Info.plist */ = {{isa = PBXFileReference; lastKnownFileType = text.plist.xml; path = Info.plist; sourceTree = "<group>"; }};
		C0DE0000000000000000F003 /* {name}.app */ = {{isa = PBXFileReference; explicitFileType = wrapper.application; includeInIndex = 0; path = "{name}.app"; sourceTree = BUILT_PRODUCTS_DIR; }};
		C0DE0000000000000000F004 /* {lib_name}.swift */ = {{isa = PBXFileReference; lastKnownFileType = sourcecode.swift; name = "{lib_name}.swift"; path = "{swift_binding}"; sourceTree = "<absolute>"; }};
		C0DE0000000000000000F005 /* {name}.xcframework */ = {{isa = PBXFileReference; lastKnownFileType = wrapper.xcframework; name = "{name}.xcframework"; path = "{xcframework_ref}"; sourceTree = "<group>"; }};
/* End PBXFileReference section */

/* Begin PBXFrameworksBuildPhase section */
		C0DE0000000000000000D002 /* Frameworks */ = {{
			isa = PBXFrameworksBuildPhase;
			buildActionMask = 2147483647;
			files = (
				C0DE0000000000000000B003 /* {name}.xcframework in Frameworks */,
			);
			runOnlyForDeploymentPostprocessing = 0;
		}};
/* End PBXFrameworksBuildPhase section */

/* Begin PBXGroup section */
		C0DE0000000000000000A003 = {{
			isa = PBXGroup;
			children = (
				C0DE0000000000000000A004 /* {name} */,
				C0DE0000000000000000F004 /* {lib_name}.swift */,
				C0DE0000000000000000F005 /* {name}.xcframework */,
				C0DE0000000000000000A005 /* Products */,
			);
			// `../…` 相对 SRCROOT（.xcodeproj 所在目录 = <out>/{platform_id}-skeleton）解析：
			// XCFramework 恒在 <out>/；Swift 绑定随 bindings_dir 走（未必在 <out> 下，
			// 故 F004 用 `<absolute>`）——二者挂在主组。
			sourceTree = "<group>";
		}};
		C0DE0000000000000000A004 /* {name} */ = {{
			isa = PBXGroup;
			children = (
				C0DE0000000000000000F001 /* App.swift */,
				C0DE0000000000000000F002 /* Info.plist */,
			);
			path = "{name}";
			sourceTree = "<group>";
		}};
		C0DE0000000000000000A005 /* Products */ = {{
			isa = PBXGroup;
			children = (
				C0DE0000000000000000F003 /* {name}.app */,
			);
			name = Products;
			sourceTree = "<group>";
		}};
/* End PBXGroup section */

/* Begin PBXNativeTarget section */
		{target_id} /* {name} */ = {{
			isa = PBXNativeTarget;
			buildConfigurationList = C0DE0000000000000000E002 /* Build configuration list for PBXNativeTarget "{name}" */;
			buildPhases = (
				C0DE0000000000000000D001 /* Sources */,
				C0DE0000000000000000D002 /* Frameworks */,
				C0DE0000000000000000D003 /* Resources */,
			);
			buildRules = (
			);
			dependencies = (
			);
			name = "{name}";
			productName = "{name}";
			productReference = C0DE0000000000000000F003 /* {name}.app */;
			productType = "com.apple.product-type.application";
		}};
/* End PBXNativeTarget section */

/* Begin PBXProject section */
		C0DE0000000000000000A001 /* Project object */ = {{
			isa = PBXProject;
			attributes = {{
				BuildIndependentTargetsInParallel = 1;
				LastUpgradeCheck = 1500;
				TargetAttributes = {{
					{target_id} = {{
						CreatedOnToolsVersion = 15.0;
					}};
				}};
			}};
			buildConfigurationList = C0DE0000000000000000E001 /* Build configuration list for PBXProject "{name}" */;
			compatibilityVersion = "Xcode 14.0";
			developmentRegion = en;
			hasScannedForEncodings = 0;
			knownRegions = (
				en,
				Base,
			);
			mainGroup = C0DE0000000000000000A003;
			productRefGroup = C0DE0000000000000000A005 /* Products */;
			projectDirPath = "";
			projectRoot = "";
			targets = (
				{target_id} /* {name} */,
			);
		}};
/* End PBXProject section */

/* Begin PBXResourcesBuildPhase section */
		C0DE0000000000000000D003 /* Resources */ = {{
			isa = PBXResourcesBuildPhase;
			buildActionMask = 2147483647;
			files = (
			);
			runOnlyForDeploymentPostprocessing = 0;
		}};
/* End PBXResourcesBuildPhase section */

/* Begin PBXSourcesBuildPhase section */
		C0DE0000000000000000D001 /* Sources */ = {{
			isa = PBXSourcesBuildPhase;
			buildActionMask = 2147483647;
			files = (
				C0DE0000000000000000B001 /* App.swift in Sources */,
				C0DE0000000000000000B002 /* {lib_name}.swift in Sources */,
			);
			runOnlyForDeploymentPostprocessing = 0;
		}};
/* End PBXSourcesBuildPhase section */

/* Begin XCBuildConfiguration section */
		C0DE0000000000000000C001 /* Debug */ = {{
			isa = XCBuildConfiguration;
			buildSettings = {{
				ALWAYS_SEARCH_USER_PATHS = NO;
				CLANG_ENABLE_MODULES = YES;
				CLANG_ENABLE_OBJC_ARC = YES;
				ENABLE_STRICT_OBJC_MSGSEND = YES;
				{deployment_key} = {deployment_target};
				ONLY_ACTIVE_ARCH = YES;
				SDKROOT = {sdkroot};
				SWIFT_ACTIVE_COMPILATION_CONDITIONS = DEBUG;
				SWIFT_OPTIMIZATION_LEVEL = "-Onone";
				SWIFT_VERSION = 5.0;
			}};
			name = Debug;
		}};
		C0DE0000000000000000C002 /* Release */ = {{
			isa = XCBuildConfiguration;
			buildSettings = {{
				ALWAYS_SEARCH_USER_PATHS = NO;
				CLANG_ENABLE_MODULES = YES;
				CLANG_ENABLE_OBJC_ARC = YES;
				ENABLE_STRICT_OBJC_MSGSEND = YES;
				{deployment_key} = {deployment_target};
				SDKROOT = {sdkroot};
				SWIFT_COMPILATION_MODE = wholemodule;
				SWIFT_OPTIMIZATION_LEVEL = "-O";
				SWIFT_VERSION = 5.0;
			}};
			name = Release;
		}};
		C0DE0000000000000000C003 /* Debug */ = {{
			isa = XCBuildConfiguration;
			buildSettings = {{
				CODE_SIGNING_ALLOWED = NO;
				CODE_SIGNING_REQUIRED = NO;
				CODE_SIGN_IDENTITY = "";
				CURRENT_PROJECT_VERSION = 1;
				GENERATE_INFOPLIST_FILE = NO;
				INFOPLIST_FILE = "{name}/Info.plist";
				LD_RUNPATH_SEARCH_PATHS = (
					"$(inherited)",
					"@executable_path/Frameworks",
				);
				MARKETING_VERSION = {version};
				PRODUCT_BUNDLE_IDENTIFIER = {identifier};
				PRODUCT_NAME = "{name}";
				SWIFT_EMIT_LOC_STRINGS = NO;
				SWIFT_VERSION = 5.0;
				TARGETED_DEVICE_FAMILY = "{device_family}";
			}};
			name = Debug;
		}};
		C0DE0000000000000000C004 /* Release */ = {{
			isa = XCBuildConfiguration;
			buildSettings = {{
				CODE_SIGNING_ALLOWED = NO;
				CODE_SIGNING_REQUIRED = NO;
				CODE_SIGN_IDENTITY = "";
				CURRENT_PROJECT_VERSION = 1;
				GENERATE_INFOPLIST_FILE = NO;
				INFOPLIST_FILE = "{name}/Info.plist";
				LD_RUNPATH_SEARCH_PATHS = (
					"$(inherited)",
					"@executable_path/Frameworks",
				);
				MARKETING_VERSION = {version};
				PRODUCT_BUNDLE_IDENTIFIER = {identifier};
				PRODUCT_NAME = "{name}";
				SWIFT_EMIT_LOC_STRINGS = NO;
				SWIFT_VERSION = 5.0;
				TARGETED_DEVICE_FAMILY = "{device_family}";
			}};
			name = Release;
		}};
/* End XCBuildConfiguration section */

/* Begin XCConfigurationList section */
		C0DE0000000000000000E001 /* Build configuration list for PBXProject "{name}" */ = {{
			isa = XCConfigurationList;
			buildConfigurations = (
				C0DE0000000000000000C001 /* Debug */,
				C0DE0000000000000000C002 /* Release */,
			);
			defaultConfigurationIsVisible = 0;
			defaultConfigurationName = Release;
		}};
		C0DE0000000000000000E002 /* Build configuration list for PBXNativeTarget "{name}" */ = {{
			isa = XCConfigurationList;
			buildConfigurations = (
				C0DE0000000000000000C003 /* Debug */,
				C0DE0000000000000000C004 /* Release */,
			);
			defaultConfigurationIsVisible = 0;
			defaultConfigurationName = Release;
		}};
/* End XCConfigurationList section */
	}};
	rootObject = C0DE0000000000000000A001 /* Project object */;
}}
"#,
        name = name,
        lib_name = lib_name,
        version = product.version,
        identifier = product.identifier,
        xcframework_ref = xcframework_ref,
        swift_binding = swift_binding.display(),
        target_id = TARGET_ID,
        // 平台差异点（T-M4-07）：SDK / 部署目标 / 设备族全取自描述符
        platform_id = platform.id,
        sdkroot = platform.sdkroot,
        deployment_key = platform.deployment_key,
        deployment_target = platform.deployment_target,
        device_family = platform.device_family,
    )
}

/// 共享 scheme（`xcodebuild archive -scheme` 的必需输入）。
///
/// 裸 CI 上 Xcode 不会为工程自动生成 scheme，缺它 `xcodebuild` 直接报
/// `does not contain a scheme named …`——故骨架自带一份共享 scheme。
pub fn skeleton_scheme(product: &ProductInfo) -> String {
    let name = &product.name;
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<Scheme LastUpgradeVersion = "1500" version = "1.7">
   <BuildAction parallelizeBuildables = "YES" buildImplicitDependencies = "YES">
      <BuildActionEntries>
         <BuildActionEntry buildForTesting = "YES" buildForRunning = "YES" buildForProfiling = "YES" buildForArchiving = "YES" buildForAnalyzing = "YES">
            <BuildableReference
               BuildableIdentifier = "primary"
               BlueprintIdentifier = "{target_id}"
               BuildableName = "{name}.app"
               BlueprintName = "{name}"
               ReferencedContainer = "container:{name}.xcodeproj">
            </BuildableReference>
         </BuildActionEntry>
      </BuildActionEntries>
   </BuildAction>
   <TestAction buildConfiguration = "Debug" selectedDebuggerIdentifier = "Xcode.DebuggerFoundation.Debugger.LLDB" selectedLauncherIdentifier = "Xcode.DebuggerFoundation.Launcher.LLDB" shouldUseLaunchSchemeArgsEnv = "YES">
      <Testables>
      </Testables>
   </TestAction>
   <LaunchAction buildConfiguration = "Debug" selectedDebuggerIdentifier = "Xcode.DebuggerFoundation.Debugger.LLDB" selectedLauncherIdentifier = "Xcode.DebuggerFoundation.Launcher.LLDB" launchStyle = "0" useCustomWorkingDirectory = "NO" ignoresPersistentStateOnLaunch = "NO" debugDocumentVersioning = "YES" debugServiceExtension = "internal" allowLocationSimulation = "YES">
      <BuildableProductRunnable runnableDebuggingMode = "0">
         <BuildableReference
            BuildableIdentifier = "primary"
            BlueprintIdentifier = "{target_id}"
            BuildableName = "{name}.app"
            BlueprintName = "{name}"
            ReferencedContainer = "container:{name}.xcodeproj">
         </BuildableReference>
      </BuildableProductRunnable>
   </LaunchAction>
   <ProfileAction buildConfiguration = "Release" shouldUseLaunchSchemeArgsEnv = "YES" savedToolIdentifier = "" useCustomWorkingDirectory = "NO" debugDocumentVersioning = "YES">
   </ProfileAction>
   <AnalyzeAction buildConfiguration = "Debug"/>
   <ArchiveAction buildConfiguration = "Release" revealArchiveInOrganizer = "YES"/>
</Scheme>
"#,
        name = name,
        target_id = TARGET_ID,
    )
}

/// 骨架 `Info.plist`（Common + 平台键位最小集）：iOS 带 `LSRequiresIPhoneOS` 与 `UI*`；
/// tvOS 不带（`ApplePlatform::ios_plist_keys`，tvOS 无该族键）。
pub fn skeleton_info_plist(product: &ProductInfo, platform: &ApplePlatform) -> String {
    let ios_keys = if platform.ios_plist_keys {
        "    <key>LSRequiresIPhoneOS</key><true/>\n    <key>UILaunchScreen</key><dict/>\n    \
         <key>UISupportedInterfaceOrientations</key>\n    <array>\n        \
         <string>UIInterfaceOrientationPortrait</string>\n    </array>\n"
    } else {
        ""
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key><string>en</string>
    <key>CFBundleDisplayName</key><string>{name}</string>
    <key>CFBundleExecutable</key><string>$(EXECUTABLE_NAME)</string>
    <key>CFBundleIdentifier</key><string>{identifier}</string>
    <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
    <key>CFBundleName</key><string>$(PRODUCT_NAME)</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>{version}</string>
    <key>CFBundleVersion</key><string>1</string>
{ios_keys}</dict>
</plist>
"#,
        name = product.name,
        identifier = product.identifier,
        version = product.version,
    )
}

/// 骨架入口（SwiftUI 最小 App；桥绑定文件由工程 Sources 编译校验 modulemap）。
pub fn skeleton_app_swift(product: &ProductInfo) -> String {
    format!(
        r#"import SwiftUI

// PolyPack 生成的宿主骨架（T-M2-08）：桥绑定模块经工程 Sources 编译，
// 真实宿主页面由 RN 宿主模板（T-M2-04）替换本文件。
@main
struct {ident}App: App {{
    var body: some Scene {{
        WindowGroup {{
            ContentView()
        }}
    }}
}}

struct ContentView: View {{
    var body: some View {{
        Text("{name}")
    }}
}}
"#,
        ident = swift_ident(product),
        name = product.name,
    )
}

/// 导出配置（`xcodebuild -exportArchive -exportOptionsPlist` 的输入）。
///
/// `signingStyle = manual` + 空 teamID：导出未签名 IPA；证书 / 描述文件由 T-M2-10
/// 签名链在构建地按需注入（不放此处，避免明文凭据入库）。
pub fn export_options_plist(method: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>method</key><string>{method}</string>
    <key>signingStyle</key><string>manual</string>
    <key>stripSwiftSymbols</key><true/>
    <key>compileBitcode</key><false/>
</dict>
</plist>
"#
    )
}

/// Swift 标识符形态（App.swift 的 `struct <ident>App`；非字母数字丢弃，数字开头前置 `App`）。
pub(crate) fn swift_ident(product: &ProductInfo) -> String {
    let mut ident: String = product
        .name
        .chars()
        .filter(|ch| ch.is_alphanumeric())
        .collect();
    if ident.is_empty() {
        ident = "PolyPack".to_string();
    }
    if ident.chars().next().is_some_and(|ch| ch.is_ascii_digit()) {
        ident.insert_str(0, "App");
    }
    ident
}

// ---------------------------------------------------------------- 命令组装
