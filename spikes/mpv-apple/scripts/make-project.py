#!/usr/bin/env python3
"""Packs the re-linked frameworks into xcframeworks and writes a minimal Xcode project with one iOS and one tvOS app.
Each app's code is probe/mpv_probe.m, and each embeds the dynamic frameworks. Libssl and Libcrypto are left out because
nothing in libmpv's link needs them. Usage: make-project.py <spike folder>"""
import hashlib, os, shutil, subprocess, sys

root = os.path.abspath(sys.argv[1])
dyn = os.path.join(root, "build/dyn")
xcout = os.path.join(root, "build/dynamic-xcframeworks")
proj = os.path.join(root, "build/project/MpvSpike.xcodeproj")
shutil.rmtree(xcout, ignore_errors=True); shutil.rmtree(os.path.dirname(proj), ignore_errors=True)
os.makedirs(xcout); os.makedirs(proj)

SKIP = {"Libssl", "Libcrypto"}
names = sorted(d[:-len(".framework")] for d in os.listdir(os.path.join(dyn, "ios")) if d.endswith(".framework"))
names = [n for n in names if n not in SKIP]
for n in names:
    cmd = ["xcodebuild", "-create-xcframework"]
    for p in ("ios", "ios-sim", "tvos", "tvos-sim"):
        cmd += ["-framework", os.path.join(dyn, p, n + ".framework")]
    cmd += ["-output", os.path.join(xcout, n + ".xcframework")]
    r = subprocess.run(cmd, capture_output=True, text=True)
    if r.returncode:
        sys.exit(f"create-xcframework failed for {n}:\n{r.stderr}")
print(f"{len(names)} dynamic xcframeworks written")


def uid(*parts):
    return hashlib.sha1("/".join(parts).encode()).hexdigest()[:24].upper()


objects = []
def add(i, body):
    objects.append(f"\t\t{i} = {{{body}}};")

src_ref = uid("src")
add(src_ref, f'isa = PBXFileReference; lastKnownFileType = sourcecode.c.objc; name = mpv_probe.m; path = "{root}/probe/mpv_probe.m"; sourceTree = "<absolute>";')
fw_refs = {}
for n in names:
    r = uid("fwref", n); fw_refs[n] = r
    add(r, f'isa = PBXFileReference; lastKnownFileType = wrapper.xcframework; name = {n}.xcframework; path = "{xcout}/{n}.xcframework"; sourceTree = "<absolute>";')

targets = []
products = []
for label, sdk, family in (("iOS", "iphoneos", "1,2"), ("tvOS", "appletvos", "3")):
    prod = uid("prod", label)
    add(prod, f'isa = PBXFileReference; explicitFileType = wrapper.application; includeInIndex = 0; path = MpvSpike{label}.app; sourceTree = BUILT_PRODUCTS_DIR;')
    products.append(prod)
    bf_src = uid("bfsrc", label)
    add(bf_src, f'isa = PBXBuildFile; fileRef = {src_ref};')
    sources = uid("sources", label)
    add(sources, f'isa = PBXSourcesBuildPhase; buildActionMask = 2147483647; files = ({bf_src},); runOnlyForDeploymentPostprocessing = 0;')
    link, embed = [], []
    for n in names:
        if n in ("Libmpv", "Libavcodec"):
            b = uid("link", label, n); link.append(b)
            add(b, f'isa = PBXBuildFile; fileRef = {fw_refs[n]};')
        e = uid("embed", label, n); embed.append(e)
        add(e, f'isa = PBXBuildFile; fileRef = {fw_refs[n]}; settings = {{ATTRIBUTES = (CodeSignOnCopy, RemoveHeadersOnCopy,); }};')
    fw_phase = uid("fwphase", label)
    add(fw_phase, f'isa = PBXFrameworksBuildPhase; buildActionMask = 2147483647; files = ({",".join(link)},); runOnlyForDeploymentPostprocessing = 0;')
    embed_phase = uid("embedphase", label)
    add(embed_phase, f'isa = PBXCopyFilesBuildPhase; buildActionMask = 2147483647; dstPath = ""; dstSubfolderSpec = 10; files = ({",".join(embed)},); name = "Embed Frameworks"; runOnlyForDeploymentPostprocessing = 0;')
    configs = []
    for conf in ("Release",):
        c = uid("tconf", label, conf); configs.append(c)
        deploy = "IPHONEOS_DEPLOYMENT_TARGET" if label == "iOS" else "TVOS_DEPLOYMENT_TARGET"
        simsdk = "iphonesimulator" if label == "iOS" else "appletvsimulator"
        add(c, f'''isa = XCBuildConfiguration; buildSettings = {{
 SDKROOT = {sdk}; SUPPORTED_PLATFORMS = "{sdk} {simsdk}"; TARGETED_DEVICE_FAMILY = "{family}"; {deploy} = 15.0;
 PRODUCT_NAME = "MpvSpike{label}"; PRODUCT_BUNDLE_IDENTIFIER = "spike.mpvapple.{label.lower()}";
 GENERATE_INFOPLIST_FILE = YES; INFOPLIST_KEY_UILaunchScreen_Generation = YES; CURRENT_PROJECT_VERSION = 1; MARKETING_VERSION = 1.0.0;
 ARCHS = arm64; ONLY_ACTIVE_ARCH = NO; CLANG_ENABLE_OBJC_ARC = YES; ENABLE_BITCODE = NO; SKIP_INSTALL = NO;
 CODE_SIGN_STYLE = Manual; CODE_SIGN_IDENTITY = "-"; DEVELOPMENT_TEAM = "";
 HEADER_SEARCH_PATHS = "{dyn}/ios/Libmpv.framework/Headers"; GCC_PREPROCESSOR_DEFINITIONS = "GLES_SILENCE_DEPRECATION=1";
 WARNING_CFLAGS = "-Wno-deprecated-declarations"; OTHER_LDFLAGS = "-framework QuartzCore -framework Metal -framework OpenGLES -framework Foundation";
 LD_RUNPATH_SEARCH_PATHS = "@executable_path/Frameworks"; DEBUG_INFORMATION_FORMAT = dwarf;
}}; name = {conf};''')
    cl = uid("tcl", label)
    add(cl, f'isa = XCConfigurationList; buildConfigurations = ({",".join(configs)},); defaultConfigurationName = Release;')
    t = uid("target", label); targets.append(t)
    add(t, f'isa = PBXNativeTarget; buildConfigurationList = {cl}; buildPhases = ({sources},{fw_phase},{embed_phase},); buildRules = (); dependencies = (); name = MpvSpike{label}; productName = MpvSpike{label}; productReference = {prod}; productType = "com.apple.product-type.application";')

pgroup = uid("products")
add(pgroup, f'isa = PBXGroup; children = ({",".join(products)},); name = Products; sourceTree = "<group>";')
main = uid("main")
add(main, f'isa = PBXGroup; children = ({src_ref},{",".join(fw_refs.values())},{pgroup},); sourceTree = "<group>";')
pconf = uid("pconf")
add(pconf, 'isa = XCBuildConfiguration; buildSettings = {}; name = Release;')
pcl = uid("pcl")
add(pcl, f'isa = XCConfigurationList; buildConfigurations = ({pconf},); defaultConfigurationName = Release;')
pj = uid("project")
add(pj, f'isa = PBXProject; attributes = {{LastUpgradeCheck = 2600;}}; buildConfigurationList = {pcl}; compatibilityVersion = "Xcode 14.0"; developmentRegion = en; hasScannedForEncodings = 0; knownRegions = (en,); mainGroup = {main}; productRefGroup = {pgroup}; projectDirPath = ""; projectRoot = ""; targets = ({",".join(targets)},);')

with open(os.path.join(proj, "project.pbxproj"), "w") as f:
    f.write("// !$*UTF8*$!\n{\n\tarchiveVersion = 1;\n\tclasses = {};\n\tobjectVersion = 56;\n\tobjects = {\n")
    f.write("\n".join(objects))
    f.write(f"\n\t}};\n\trootObject = {pj};\n}}\n")
print("project written")
