//! PowerShell Constrained Language Mode allowed types.
//!
//! Microsoft's CLM restricts .NET type usage to this allowlist when PS runs
//! under AppLocker/WDAC system lockdown. Types NOT in this set trigger ask.

use once_cell::sync::Lazy;
use std::collections::HashSet;

pub static CLM_ALLOWED_TYPES: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    [
        // Type accelerators (short names as they appear in AST TypeName.Name)
        // SECURITY: 'adsi' and 'adsisearcher' REMOVED — network bind hazard.
        "alias", "allowemptycollection", "allowemptystring", "allownull",
        "argumentcompleter", "argumentcompletions", "array", "bigint", "bool",
        "byte", "char", "cimclass", "cimconverter", "ciminstance",
        // 'cimsession' REMOVED — network bind hazard.
        "cimtype", "cmdletbinding", "cultureinfo", "datetime", "decimal",
        "double", "dsclocalconfigurationmanager", "dscproperty", "dscresource",
        "experimentaction", "experimental", "experimentalfeature", "float",
        "guid", "hashtable", "int", "int16", "int32", "int64", "ipaddress",
        "ipendpoint", "long", "mailaddress", "norunspaceaffinity", "nullstring",
        "objectsecurity", "ordered", "outputtype", "parameter", "physicaladdress",
        "pscredential", "pscustomobject", "psdefaultvalue", "pslistmodifier",
        "psobject", "psprimitivedictionary", "pstypenameattribute", "ref",
        "regex", "sbyte", "securestring", "semver", "short", "single", "string",
        "supportswildcards", "switch", "timespan", "uint", "uint16", "uint32",
        "uint64", "ulong", "uri", "ushort", "validatecount", "validatedrive",
        "validatelength", "validatenotnull", "validatenotnullorempty",
        "validatenotnullorwhitespace", "validatepattern", "validaterange",
        "validatescript", "validateset", "validatetrusteddata", "validateuserdrive",
        "version", "void", "wildcardpattern",
        // SECURITY: 'wmi', 'wmiclass', 'wmisearcher' REMOVED — network bind hazard.
        "x500distinguishedname", "x509certificate", "xml",
        // Full System.* names
        "system.array", "system.boolean", "system.byte", "system.char",
        "system.datetime", "system.decimal", "system.double", "system.guid",
        "system.int16", "system.int32", "system.int64",
        "system.numerics.biginteger", "system.sbyte", "system.single",
        "system.string", "system.timespan", "system.uint16", "system.uint32",
        "system.uint64", "system.uri", "system.version", "system.void",
        "system.collections.hashtable", "system.text.regularexpressions.regex",
        "system.globalization.cultureinfo", "system.net.ipaddress",
        "system.net.ipendpoint", "system.net.mail.mailaddress",
        "system.net.networkinformation.physicaladdress", "system.security.securestring",
        "system.security.cryptography.x509certificates.x509certificate",
        "system.security.cryptography.x509certificates.x500distinguishedname",
        "system.xml.xmldocument",
        // System.Management.Automation.*
        "system.management.automation.pscredential",
        "system.management.automation.pscustomobject",
        "system.management.automation.pslistmodifier",
        "system.management.automation.psobject",
        "system.management.automation.psprimitivedictionary",
        "system.management.automation.psreference",
        "system.management.automation.semanticversion",
        "system.management.automation.switchparameter",
        "system.management.automation.wildcardpattern",
        "system.management.automation.language.nullstring",
        // Microsoft.Management.Infrastructure.* (cimsession FQ REMOVED)
        "microsoft.management.infrastructure.cimclass",
        "microsoft.management.infrastructure.cimconverter",
        "microsoft.management.infrastructure.ciminstance",
        "microsoft.management.infrastructure.cimtype",
        // Other FQ equivalents
        "system.collections.specialized.ordereddictionary",
        "system.security.accesscontrol.objectsecurity",
        "object", "system.object",
        "microsoft.powershell.commands.modulespecification",
    ].into_iter().collect()
});

/// Normalize a type name from AST TypeName.FullName or TypeName.Name.
/// Handles array suffix ([]) and generic brackets.
pub fn normalize_type_name(name: &str) -> String {
    let lower = name.to_lowercase();
    // Strip array suffix: "String[]" → "string"
    let no_array = lower.trim_end_matches("[]");
    // Strip generic args: "List[int]" → "list"
    if let Some(pos) = no_array.find('[') {
        no_array[..pos].trim().to_string()
    } else {
        no_array.trim().to_string()
    }
}

/// True if typeName (from AST) is in Microsoft's CLM allowlist.
pub fn is_clm_allowed_type(type_name: &str) -> bool {
    let normalized = normalize_type_name(type_name);
    CLM_ALLOWED_TYPES.contains(normalized.as_str())
}
