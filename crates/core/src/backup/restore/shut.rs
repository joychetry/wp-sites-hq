// SPDX-License-Identifier: GPL-3.0-or-later
//! Files that do nothing but refuse everybody: the `.htaccess` a shop puts beside its downloads, or a backup plugin beside
//! its dumps.
//!
//! When a folder stays because of what the lists left out, everything else in it goes. Without this file what stays could
//! be public. But any other `.htaccess` could make the server run a `.zip` as PHP, so one stays only if every byte of it is
//! known. The texts are those WordPress plugins write, and how people write the same by hand. A line that isn't about
//! refusing (a comment, no list of the folder, which page is its first) does nothing where nobody gets anything.
//!
//! Never add one that lets somebody have something, sets a type or a handler, or runs a rule.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use sha2::{Digest, Sha256};

use super::super::keys::hex;

/// By size: the sums of all texts that long.
type Sums = HashMap<u64, HashSet<String>>;

static HTACCESS: LazyLock<Sums> = LazyLock::new(|| sums(htaccess()));
static WEB_CONFIG: LazyLock<Sums> = LazyLock::new(|| sums(web_config()));
static INDEX: LazyLock<Sums> = LazyLock::new(|| sums(index()));

/// Whether it can be what keeps visitors out of its folder.
pub(super) fn keeps_out(name: &[u8]) -> bool {
    [&b".htaccess"[..], b"web.config"]
        .iter()
        .any(|n| name.eq_ignore_ascii_case(n))
}

/// What a file of this name and size has to be to stay. `None`: this name never does.
pub(super) fn known(name: &[u8], size: u64) -> Option<Vec<&'static str>> {
    let of: &Sums = match name.to_ascii_lowercase().as_slice() {
        b".htaccess" => &HTACCESS,
        b"web.config" => &WEB_CONFIG,
        b"index.php" | b"index.html" => &INDEX,
        _ => return None,
    };
    Some(of.get(&size).into_iter().flatten().map(|s| &**s).collect())
}

/// Each with and without a line feed at its end, and as Windows writes it.
fn sums(texts: Vec<String>) -> Sums {
    let mut out = Sums::new();
    for text in texts {
        let text = text.trim_end_matches('\n');
        for text in [text.to_owned(), format!("{text}\n")] {
            for text in [text.replace('\n', "\r\n"), text] {
                let sum = hex(&Sha256::digest(&text));
                out.entry(text.len() as u64).or_default().insert(sum);
            }
        }
    }
    out
}

/// Those that aren't written like the others.
const OWN: [&str; 9] = [
    // Contact Form 7
    "# Apache 2.4+\n<IfModule authz_core_module>\n    Require all denied\n</IfModule>\n\n# Apache 2.2\n<IfModule !authz_core_module>\n    Deny from all\n</IfModule>",
    // Download Monitor, when it is turned on and from its settings
    "# Apache 2.4 and up\n\t\t<IfModule mod_authz_core.c>\n\t\tRequire all denied\n\t\t</IfModule>\n\n\t\t# Apache 2.3 and down\n\t\t<IfModule !mod_authz_core.c>\n\t\tOrder Allow,Deny\n\t\tDeny from all\n\t\t</IfModule>",
    "# Apache 2.4 and up\n\t<IfModule mod_authz_core.c>\n\tRequire all denied\n\t</IfModule>\n\n\t# Apache 2.3 and down\n\t<IfModule !mod_authz_core.c>\n\tOrder Allow,Deny\n\tDeny from all\n\t</IfModule>",
    // BackWPup, today and before
    "<Files \"*\">\n<IfModule mod_authz_core.c>\nRequire all denied\n</IfModule>\n<IfModule !mod_authz_core.c>\n<IfModule mod_access_compat>\nDeny from all\n</IfModule>\n</IfModule>\n</Files>",
    "<Files \"*\">\n<IfModule mod_access.c>\nDeny from all\n</IfModule>\n<IfModule !mod_access_compat>\n<IfModule mod_authz_host.c>\nDeny from all\n</IfModule>\n</IfModule>\n<IfModule mod_access_compat>\nDeny from all\n</IfModule>\n</Files>",
    // Total Upkeep
    "<IfModule mod_access_compat.c>\nOrder Allow,Deny\nDeny from all\n</IfModule>\nOptions -Indexes",
    // The reports of WooCommerce
    "DirectoryIndex index.php index.html\ndeny from all",
    // WP Database Backup
    "# Disable public access to this folder\n<IfModule mod_authz_core.c>\n    Require all denied\n</IfModule>\n<IfModule !mod_authz_core.c>\n    Deny from all\n</IfModule>",
    // WP File Manager
    "# Deny direct access to all files in this directory.\n# This is a defense-in-depth measure only; it has no effect on\n# non-Apache web servers (e.g. Nginx) and must not be relied upon\n# as the sole protection for these files.\n<IfModule mod_authz_core.c>\n    Require all denied\n</IfModule>\n<IfModule !mod_authz_core.c>\n    Order allow,deny\n    Deny from all\n</IfModule>",
];

fn htaccess() -> Vec<String> {
    let mut out: Vec<String> = OWN.iter().map(|t| (*t).to_owned()).collect();
    let orders = [
        "",
        "order deny,allow\n",
        "Order deny,allow\n",
        "Order Deny,Allow\n",
        "order allow,deny\n",
        "Order allow,deny\n",
        "Order Allow,Deny\n",
    ];
    let denies = [
        "deny from all",
        "Deny from all",
        "Deny from All",
        "Deny From All",
        "DENY FROM ALL",
    ];
    let mut plain = vec!["Require all denied".to_owned()];
    for order in orders {
        for deny in denies {
            plain.push(format!("{order}{deny}"));
            // Nobody writes these in between.
            if order.starts_with('o') || deny.contains("From") || deny.contains("FROM") {
                continue;
            }
            for module in ["mod_authz_core.c", "authz_core_module"] {
                for tab in ["", "\t", "  ", "    "] {
                    let order = match order {
                        "" => String::new(),
                        o => format!("{tab}{o}"),
                    };
                    for gap in ["", "\n"] {
                        plain.push(format!(
                            "<IfModule {module}>\n{tab}Require all denied\n</IfModule>\n{gap}<IfModule !{module}>\n{order}{tab}{deny}\n</IfModule>"
                        ));
                    }
                }
            }
        }
    }
    out.extend(plain.iter().map(|t| format!("Options -Indexes\n{t}")));
    out.extend(plain);
    // What WordPress puts around the lines of a plugin.
    let marked = |name: &str, text: &str| {
        format!(
            "\n# BEGIN {name}\n# The directives (lines) between \"BEGIN {name}\" and \"END {name}\" are\n# dynamically generated, and should only be modified via WordPress filters.\n# Any changes to the directives between these markers will be overwritten.\n{text}\n# END {name}"
        )
    };
    for what in ["cache", "export"] {
        out.push(marked("WPForms", &format!(
            "# Disable access for any file in the {what} dir.\n# Apache 2.2\n<IfModule !authz_core_module>\n\tDeny from all\n</IfModule>\n\n# Apache 2.4+\n<IfModule authz_core_module>\n\tRequire all denied\n</IfModule>"
        )));
    }
    out.push(marked(
        "Forminator",
        "<IfModule mod_authz_core.c>\n\tRequire all denied\n</IfModule>\n<IfModule !mod_authz_core.c>\n\tOrder deny,allow\n\tDeny from all\n</IfModule>",
    ));
    out
}

/// For Microsoft's server.
fn web_config() -> Vec<String> {
    let deny = [
        "<authorization>",
        "+<deny users=\"*\" />",
        "</authorization>",
    ];
    let add = [
        "<security>",
        "+<authorization>",
        "++<remove users=\"*\" roles=\"\" verbs=\"\" />",
        "++<add accessType=\"Deny\" users=\"*\" />",
        "+</authorization>",
        "</security>",
    ];
    let mut out = vec![];
    for head in ["", "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n"] {
        for tab in ["", "\t", "  ", "    "] {
            for rule in [&deny[..], &add[..]] {
                let rule = rule.iter().map(|l| format!("++{l}\n"));
                let text = format!(
                    "<configuration>\n+<system.webServer>\n{}+</system.webServer>\n</configuration>",
                    rule.collect::<String>()
                );
                out.push(format!("{head}{}", text.replace('+', tab)));
            }
        }
    }
    out
}

/// The page that is there so that nobody gets a list of the folder.
fn index() -> Vec<String> {
    let mut out = vec![String::new(), "<?php".into()];
    for before in ["\n", " ", "\n\n"] {
        for says in ["Silence is golden", "silence is golden"] {
            for after in ["", ".", "\n?>", ".\n?>", " ?>", ". ?>"] {
                out.push(format!("<?php{before}// {says}{after}"));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stays(name: &str, text: &str) -> bool {
        let sum = hex(&Sha256::digest(text));
        known(name.as_bytes(), text.len() as u64).is_some_and(|k| k.contains(&&*sum))
    }

    #[test]
    fn what_plugins_write_to_refuse_everybody_is_known() {
        for text in [
            // WooCommerce, UpdraftPlus, Backuply; Ninja Forms, JetBackup, WP Activity Log
            "deny from all",
            "Deny from all",
            // All In One WP Security
            "order deny,allow\ndeny from all\n",
            // WP Migrate
            "Options -Indexes\r\nDeny from all",
            // Wordfence
            "<IfModule mod_authz_core.c>\n\tRequire all denied\n</IfModule>\n<IfModule !mod_authz_core.c>\n\tOrder deny,allow\n\tDeny from all\n</IfModule>",
            // WP All Import
            "<IfModule mod_authz_core.c>\n\tRequire all denied\n</IfModule>\n<IfModule !mod_authz_core.c>\n\tOrder deny,allow\n\tDeny from all\n</IfModule>\n",
            // Duplicator
            "<IfModule mod_authz_core.c>\n    Require all denied\n</IfModule>\n<IfModule !mod_authz_core.c>\n    Order Allow,Deny\n    Deny from All\n</IfModule>",
            // MailPoet, on Windows too
            "<IfModule mod_authz_core.c>\nRequire all denied\n</IfModule>\n<IfModule !mod_authz_core.c>\nDeny from all\n</IfModule>\n",
            "<IfModule mod_authz_core.c>\r\nRequire all denied\r\n</IfModule>\r\n<IfModule !mod_authz_core.c>\r\nDeny from all\r\n</IfModule>\r\n",
            // By hand
            "DENY FROM ALL\r\n",
            "Require all denied\n",
        ] {
            assert!(stays(".htaccess", text), "{text}");
        }
        for text in OWN {
            assert!(stays(".htaccess", text), "{text}");
        }
        // UpdraftPlus, BackWPup, JetBackup
        for text in [
            "<configuration>\n<system.webServer>\n<authorization>\n<deny users=\"*\" />\n</authorization>\n</system.webServer>\n</configuration>\n",
            "<configuration>\n\t<system.webServer>\n\t\t<authorization>\n\t\t\t<deny users=\"*\" />\n\t\t</authorization>\n\t</system.webServer>\n</configuration>",
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<configuration>\n    <system.webServer>\n        <security>\n            <authorization>\n                <remove users=\"*\" roles=\"\" verbs=\"\" />\n                <add accessType=\"Deny\" users=\"*\" />\n            </authorization>\n        </security>\n    </system.webServer>\n</configuration>",
        ] {
            assert!(stays("Web.config", text), "{text}");
        }
        for text in [
            "",
            "<?php\n// Silence is golden.\n",
            "<?php // silence is golden",
            "<?php\r\n// Silence is golden\r\n?>",
        ] {
            assert!(
                stays("index.php", text) && stays("index.html", text),
                "{text}"
            );
        }
    }

    #[test]
    fn whatever_else_a_file_does_it_is_not_known() {
        for more in [
            "AddType application/x-httpd-php .zip",
            "AddHandler application/x-httpd-php .zip",
            "SetHandler application/x-httpd-php",
            "php_value auto_prepend_file x.zip",
            "Allow from all",
            "Satisfy Any",
            " ",
            "#",
        ] {
            for text in [
                format!("deny from all\n{more}"),
                format!("{more}\ndeny from all"),
            ] {
                assert!(!stays(".htaccess", &text), "{text}");
            }
        }
        for text in [
            "",
            "deny from al",
            "deny from all\n\n",
            "\tdeny from all",
            "deny from all\r",
            "Options -Indexes",
            // It lets pictures through, and .wpress files get a type.
            "Options -Indexes\ndeny from all\n<FilesMatch '\\.(jpg|jpeg|png|gif|mp3|ogg|webp|avif)$'>\nOrder Allow,Deny\nAllow from all\n</FilesMatch>\n",
            "<IfModule mod_mime.c>\n\tAddType application/octet-stream .wpress\n</IfModule>",
        ] {
            assert!(!stays(".htaccess", text), "{text}");
        }
        assert!(!stays(
            "index.php",
            "<?php eval($_POST[0]); // Silence is golden."
        ));
        // Each name has its own texts, and most have none.
        assert!(!stays("index.php", "deny from all") && !stays("web.config", "deny from all"));
        assert_eq!(known(b".user.ini", 0), None);
        assert_eq!(known(b"evil.htaccess", 13), None);
    }

    /// Whoever adds a text has to see this fail when it does more than refuse.
    #[test]
    fn no_known_text_gives_anything_to_anybody() {
        let mut lines: Vec<String> = (htaccess().iter())
            .flat_map(|t| t.lines().map(|l| l.trim().to_ascii_lowercase()))
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .collect();
        lines.sort();
        lines.dedup();
        for l in &lines {
            let fine = l.starts_with("<ifmodule ")
                || l.starts_with("</")
                || [
                    "<files \"*\">",
                    "require all denied",
                    "deny from all",
                    "order deny,allow",
                    "order allow,deny",
                    "options -indexes",
                    "directoryindex index.php index.html",
                ]
                .contains(&&**l);
            assert!(fine, "{l}");
        }
        for text in htaccess() {
            let text = text.to_ascii_lowercase();
            assert!(text.contains("deny from all") || text.contains("require all denied"));
        }
        assert!(
            HTACCESS.values().all(|s| s.len() < 100),
            "the site is asked for each"
        );
    }
}
