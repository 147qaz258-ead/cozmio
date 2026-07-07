//! CMDLET_ALLOWLIST data for PowerShell read-only command validation.
//!
//! Extracted from readOnlyValidation.rs to keep the main file under 300 lines.
//! Every entry from the TypeScript source is included.

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Configuration for an allowlisted command.
/// Callback fields are represented as None with a comment noting the TS callback name.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandConfig {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub safe_flags: Vec<&'static str>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_all_flags: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regex: Option<String>,
    // additionalCommandIsDangerousCallback not representable in static Rust data.
    // TS callbacks (argLeaksValue, hostname positional check, etc.) are handled
    // inline in readOnlyValidation.rs is_allowlisted_command.
}

/// External command config from shared shell validation module.
/// TODO: replace with actual type when shell validation is ported.
#[derive(Debug, Clone, Default)]
pub struct ExternalCommandConfig {
    pub has_additional_callback: bool,
}

fn cfg(flags: Vec<&'static str>) -> CommandConfig {
    CommandConfig { safe_flags: flags, allow_all_flags: None, regex: None }
}
fn cfg_all() -> CommandConfig {
    CommandConfig { safe_flags: vec![], allow_all_flags: Some(true), regex: None }
}

pub static CMDLET_ALLOWLIST: Lazy<HashMap<&'static str, CommandConfig>> = Lazy::new(|| {
    let mut m: HashMap<&'static str, CommandConfig> = HashMap::new();
    // === Filesystem (read-only) ===
    m.insert("get-childitem", cfg(vec!["-Path","-LiteralPath","-Filter","-Include","-Exclude","-Recurse","-Depth","-Name","-Force","-Attributes","-Directory","-File","-Hidden","-ReadOnly","-System"]));
    m.insert("get-content", cfg(vec!["-Path","-LiteralPath","-TotalCount","-Head","-Tail","-Raw","-Encoding","-Delimiter","-ReadCount"]));
    m.insert("get-item", cfg(vec!["-Path","-LiteralPath","-Force","-Stream"]));
    m.insert("get-itemproperty", cfg(vec!["-Path","-LiteralPath","-Name"]));
    m.insert("test-path", cfg(vec!["-Path","-LiteralPath","-PathType","-Filter","-Include","-Exclude","-IsValid","-NewerThan","-OlderThan"]));
    m.insert("resolve-path", cfg(vec!["-Path","-LiteralPath","-Relative"]));
    m.insert("get-filehash", cfg(vec!["-Path","-LiteralPath","-Algorithm","-InputStream"]));
    m.insert("get-acl", cfg(vec!["-Path","-LiteralPath","-Audit","-Filter","-Include","-Exclude"]));
    // === Navigation (read-only) ===
    m.insert("set-location", cfg(vec!["-Path","-LiteralPath","-PassThru","-StackName"]));
    m.insert("push-location", cfg(vec!["-Path","-LiteralPath","-PassThru","-StackName"]));
    m.insert("pop-location", cfg(vec!["-PassThru","-StackName"]));
    // === Text searching/filtering ===
    m.insert("select-string", cfg(vec!["-Path","-LiteralPath","-Pattern","-InputObject","-SimpleMatch","-CaseSensitive","-Quiet","-List","-NotMatch","-AllMatches","-Encoding","-Context","-Raw","-NoEmphasis"]));
    // === Data conversion (pure transforms) ===
    m.insert("convertto-json", cfg(vec!["-InputObject","-Depth","-Compress","-EnumsAsStrings","-AsArray"]));
    m.insert("convertfrom-json", cfg(vec!["-InputObject","-Depth","-AsHashtable","-NoEnumerate"]));
    m.insert("convertto-csv", cfg(vec!["-InputObject","-Delimiter","-NoTypeInformation","-NoHeader","-UseQuotes"]));
    m.insert("convertfrom-csv", cfg(vec!["-InputObject","-Delimiter","-Header","-UseCulture"]));
    m.insert("convertto-xml", cfg(vec!["-InputObject","-Depth","-As","-NoTypeInformation"]));
    m.insert("convertto-html", cfg(vec!["-InputObject","-Property","-Head","-Title","-Body","-Pre","-Post","-As","-Fragment"]));
    m.insert("format-hex", cfg(vec!["-Path","-LiteralPath","-InputObject","-Encoding","-Count","-Offset"]));
    // === Object inspection (read-only) ===
    m.insert("get-member", cfg(vec!["-InputObject","-MemberType","-Name","-Static","-View","-Force"]));
    m.insert("get-unique", cfg(vec!["-InputObject","-AsString","-CaseInsensitive","-OnType"]));
    m.insert("compare-object", cfg(vec!["-ReferenceObject","-DifferenceObject","-Property","-SyncWindow","-CaseSensitive","-Culture","-ExcludeDifferent","-IncludeEqual","-PassThru"]));
    // select-xml REMOVED: XXE hazard
    m.insert("join-string", cfg(vec!["-InputObject","-Property","-Separator","-OutputPrefix","-OutputSuffix","-SingleQuote","-DoubleQuote","-FormatString"]));
    // Test-Json REMOVED: $ref external URL fetch
    m.insert("get-random", cfg(vec!["-InputObject","-Minimum","-Maximum","-Count","-SetSeed","-Shuffle"]));
    // === Path utilities ===
    m.insert("convert-path", cfg(vec!["-Path","-LiteralPath"]));
    m.insert("join-path", cfg(vec!["-Path","-ChildPath","-AdditionalChildPath"]));
    m.insert("split-path", cfg(vec!["-Path","-LiteralPath","-Qualifier","-NoQualifier","-Parent","-Leaf","-LeafBase","-Extension","-IsAbsolute"]));
    // === Additional system info ===
    m.insert("get-hotfix", cfg(vec!["-Id","-Description"]));
    m.insert("get-itempropertyvalue", cfg(vec!["-Path","-LiteralPath","-Name"]));
    m.insert("get-psprovider", cfg(vec!["-PSProvider"]));
    // === Process/System info ===
    m.insert("get-process", cfg(vec!["-Name","-Id","-Module","-FileVersionInfo","-IncludeUserName"]));
    m.insert("get-service", cfg(vec!["-Name","-DisplayName","-DependentServices","-RequiredServices","-Include","-Exclude"]));
    m.insert("get-computerinfo", cfg_all());
    m.insert("get-host", cfg_all());
    m.insert("get-date", cfg(vec!["-Date","-Format","-UFormat","-DisplayHint","-AsUTC"]));
    m.insert("get-location", cfg(vec!["-PSProvider","-PSDrive","-Stack","-StackName"]));
    m.insert("get-psdrive", cfg(vec!["-Name","-PSProvider","-Scope"]));
    // Get-Command REMOVED: module autoload hazard
    m.insert("get-module", cfg(vec!["-Name","-ListAvailable","-All","-FullyQualifiedName","-PSEdition"]));
    // Get-Help REMOVED: same module autoload hazard as Get-Command
    m.insert("get-alias", cfg(vec!["-Name","-Definition","-Scope","-Exclude"]));
    m.insert("get-history", cfg(vec!["-Id","-Count"]));
    m.insert("get-culture", cfg_all());
    m.insert("get-uiculture", cfg_all());
    m.insert("get-timezone", cfg(vec!["-Name","-Id","-ListAvailable"]));
    m.insert("get-uptime", cfg_all());
    // === Output & misc — TS callback: argLeaksValue for write-output/write-host/start-sleep ===
    // TS callback: additionalCommandIsDangerousCallback = argLeaksValue
    m.insert("write-output", cfg(vec!["-InputObject","-NoEnumerate"]));
    m.insert("write-host", cfg(vec!["-Object","-NoNewline","-Separator","-ForegroundColor","-BackgroundColor"]));
    m.insert("start-sleep", cfg(vec!["-Seconds","-Milliseconds","-Duration"]));
    // TS callback: additionalCommandIsDangerousCallback = argLeaksValue
    m.insert("format-table", cfg_all());
    m.insert("format-list", cfg_all());
    m.insert("format-wide", cfg_all());
    m.insert("format-custom", cfg_all());
    m.insert("measure-object", cfg_all());
    m.insert("select-object", cfg_all());
    m.insert("sort-object", cfg_all());
    m.insert("group-object", cfg_all());
    m.insert("where-object", cfg_all());
    m.insert("out-string", cfg_all());
    m.insert("out-host", cfg_all());
    // === Network info ===
    m.insert("get-netadapter", cfg(vec!["-Name","-InterfaceDescription","-InterfaceIndex","-Physical"]));
    m.insert("get-netipaddress", cfg(vec!["-InterfaceIndex","-InterfaceAlias","-AddressFamily","-Type"]));
    m.insert("get-netipconfiguration", cfg(vec!["-InterfaceIndex","-InterfaceAlias","-Detailed","-All"]));
    m.insert("get-netroute", cfg(vec!["-InterfaceIndex","-InterfaceAlias","-AddressFamily","-DestinationPrefix"]));
    m.insert("get-dnsclientcache", cfg(vec!["-Entry","-Name","-Type","-Status","-Section","-Data"]));
    m.insert("get-dnsclient", cfg(vec!["-InterfaceIndex","-InterfaceAlias"]));
    // === Event log ===
    m.insert("get-eventlog", cfg(vec!["-LogName","-Newest","-After","-Before","-EntryType","-Index","-InstanceId","-Message","-Source","-UserName","-AsBaseObject","-List"]));
    m.insert("get-winevent", cfg(vec!["-LogName","-ListLog","-ListProvider","-ProviderName","-Path","-MaxEvents","-FilterXPath","-Force","-Oldest"]));
    // === WMI/CIM — Get-WmiObject/Get-CimInstance REMOVED: network request hazard ===
    m.insert("get-cimclass", cfg(vec!["-ClassName","-Namespace","-MethodName","-PropertyName","-QualifierName"]));
    // === External commands (git/gh/docker) — shared validation ===
    m.insert("git", cfg(vec![]));
    m.insert("gh", cfg(vec![]));
    m.insert("docker", cfg(vec![]));
    // === Windows-specific — TS callbacks: ipconfig/hostname/route positional checks ===
    m.insert("ipconfig", cfg(vec!["/all","/displaydns","/allcompartments"]));
    m.insert("netstat", cfg(vec!["-a","-b","-e","-f","-n","-o","-p","-q","-r","-s","-t","-x","-y"]));
    m.insert("systeminfo", cfg(vec!["/FO","/NH"]));
    m.insert("tasklist", cfg(vec!["/M","/SVC","/V","/FI","/FO","/NH"]));
    m.insert("where.exe", cfg_all());
    m.insert("hostname", cfg(vec!["-a","-d","-f","-i","-I","-s","-y","-A"]));
    m.insert("whoami", cfg(vec!["/user","/groups","/claims","/priv","/logonid","/all","/fo","/nh"]));
    m.insert("ver", cfg_all());
    m.insert("arp", cfg(vec!["-a","-g","-v","-N"]));
    m.insert("route", cfg(vec!["print","PRINT","-4","-6"]));
    m.insert("getmac", cfg(vec!["/FO","/NH","/V"]));
    // === Cross-platform CLI tools ===
    m.insert("file", cfg(vec!["-b","--brief","-i","--mime","-L","--dereference","--mime-type","--mime-encoding","-z","--uncompress","-p","--preserve-date","-k","--keep-going","-r","--raw","-v","--version","-0","--print0","-s","--special-files","-l","-F","--separator","-e","-P","-N","--no-pad","-E","--extension"]));
    m.insert("tree", cfg(vec!["/F","/A","/Q","/L"]));
    m.insert("findstr", cfg(vec!["/B","/E","/L","/R","/S","/I","/X","/V","/N","/M","/O","/P","/C","/G","/D","/A"]));
    // === Package managers ===
    m.insert("dotnet", cfg(vec![]));
    // man/help REMOVED: alias to removed Get-Help
    m
});
