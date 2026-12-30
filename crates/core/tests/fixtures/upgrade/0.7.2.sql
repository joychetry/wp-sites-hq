-- SPDX-License-Identifier: GPL-3.0-or-later
-- A data folder WP Sites HQ 0.7.2 filled itself; see README.md. Every name, address and token in it is made up.
PRAGMA foreign_keys=OFF;
BEGIN TRANSACTION;
CREATE TABLE credentials (
    name       TEXT PRIMARY KEY NOT NULL,
    blob       BLOB NOT NULL,
    updated_at INTEGER NOT NULL DEFAULT (unixepoch())
) STRICT;
INSERT INTO credentials VALUES('site:1',x'a5ef2677ea61e1d62823aeebb9337da63993b659cae20819fab2069e99769516513caf1bfce1190075bb4b06a6c56eaba1eb86d9dd4a33dae23b0d6d1608cf00ad03867d1997b29feead71e776d8c9899fb3f08b042957f657c9b59d0a6f125449faa1ea64e453dbf5be7745220aa0e40cd296159bcade78403f2d706c89ac1f0806c939c5dd9b',1798533643);
INSERT INTO credentials VALUES('site:2',x'65ea2d7b8a155f9f1e0f781c1b93fba2b334cd5f45a1dca008545b045bc6d4c73b21ce349ad950fb18d625f71f8729dd25247a1825c42ef85b68a24e652cba020b8ffe6e9159d970e0cf10034fdb80d45bd002e952ab8e0fed5e7f4f586930263fdb416fdd4f069410f6fdb715384eca2476d8a103d5dd3e0f9d4578c2b410067208de5852e0d3',1798533643);
INSERT INTO credentials VALUES('site:2:folder',x'afac3ebbae01fa0be0be823b6cefb6763a4bb11bf15cf6630d50010ff56b4d956f5e01dc005e8ac4605d8705a1c1c06d843b5b655f2933c794e275f2bbf48bbcaf39c4eebef9e828a99aba9ba3124e85ed06ac9ec78821d18b7b',1798533632);
INSERT INTO credentials VALUES('site:3',x'1b1432015efb8e8bc853a429ef16958b297979156b0876ec034e4a68e43b06912000c8ec6195c556b8911bddba4d90301103863af3204907b6e24489e414013e477a55821631cafdbbed6d4554b0257f64a86e645aeaf260500cf9ddee79e6a8e5acb76e996b5c',1798533632);
INSERT INTO credentials VALUES('site:4',x'2e01f5d824d6cfddd290664ce67129d99be8cc244002fbbab3ba15f8676d92b03e28250896f1bd05fa9c2cd34e82f96a87a3846eb2aaac4da852140af0463ee93eeabd65ba8733f1ec9ce2742fbe7467574c70c433e28ff3408786a819194a88d157cb78e65b74265ebf0dced69b5283da1f0caaab22dd20987f71602aea1ab2f3b8c943771a60',1798533643);
INSERT INTO credentials VALUES('site:1:agent',x'3a6a982fce67de55046c25bdf4ca4e398cdc912a778bf227a505de42a71f92fc20b0fb472987df1b5a050846bcbeb9695923b3ebf2deae0ab2327a77900520ee4889c545b202c332d03008ede130ac296579c0fb298dfd3fd2bda3b95599fad6784f74d10bc854506d79218dcd9c92985bc46237cc606560bc0307bdf381cfdfbbdfbe7e63cdb16517f25377f60ce709323e91',1798533643);
CREATE TABLE site_groups (
    id   INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE
) STRICT;
INSERT INTO site_groups VALUES(1,'Bakeries');
CREATE TABLE sites (
    id            INTEGER PRIMARY KEY,
    url           TEXT NOT NULL UNIQUE,
    name          TEXT NOT NULL,
    mode          TEXT NOT NULL CHECK (mode IN ('classic_monks', 'basic')),
    -- The MCP URL from the protected-resource document, or the REST root in Basic mode.
    api_url       TEXT NOT NULL,
    -- JSON: issuer, token and revocation endpoints, client id. Classic Monks only.
    oauth         TEXT,
    username      TEXT,
    wp_version    TEXT,
    php_version   TEXT,
    cm_version    TEXT,
    capabilities  TEXT NOT NULL DEFAULT '{}',
    sign_in_again INTEGER NOT NULL DEFAULT 0,
    health        TEXT NOT NULL DEFAULT 'unknown'
                  CHECK (health IN ('unknown', 'ok', 'warning', 'down')),
    health_detail TEXT NOT NULL DEFAULT '',
    checked_at    INTEGER,
    group_id      INTEGER REFERENCES site_groups (id) ON DELETE SET NULL,
    added_at      INTEGER NOT NULL DEFAULT (unixepoch())
, agent_oauth TEXT, client_id INTEGER REFERENCES clients (id) ON DELETE SET NULL, icon TEXT) STRICT;
INSERT INTO sites VALUES(1,'http://127.0.0.1:10001','Test Site','classic_monks','http://127.0.0.1:10001/wp-json/classic-monks/v1/mcp','{"issuer":"http://127.0.0.1:10001","token_endpoint":"http://127.0.0.1:10001/wp-json/classic-monks/v1/oauth/token","revocation_endpoint":"http://127.0.0.1:10001/wp-json/classic-monks/v1/oauth/revoke","client_id":"cmc_test_1"}',NULL,'7.1.3','8.4.26','2.6.0-dev','{"abilities":["get-posts","update-post","get-site-snapshot","list-plugin-versions","update-plugin","rollback-plugin","activate-plugin","deactivate-plugin","uninstall-plugin","set-plugin-auto-update","install-plugin","install-zip","get-http-status","get-error-log-since","verify-core-checksums","verify-plugin-checksums","list-post-types","get-post-by-id","get-terms","get-media","create-post","delete-post","import-media-from-url","get-post-meta","list-revisions","restore-revision","untrash-post","upload-media","update-media","replace-media","restore-replaced-media","trash-media","restore-media","get-acf-fields","update-acf-fields","get-users","create-user","update-user","delete-user","send-password-reset","get-comments","moderate-comment","reply-to-comment","create-login-link","get-features","update-features","get-settings-schema","get-settings","update-settings","list-ai-activity","undo-operation","list-pending-approvals","get-404-report","get-search-report","get-unused-media-report","get-login-security-report","get-2fa-report","list-products","get-store-overview","update-products","get-hq-status"],"approvals":true,"connector":{"hosts":[{"connector":"1.1.0","name":"Classic Monks Pro","version":"2.6.0-dev"},{"connector":"1.1.0","name":"WP Sites HQ","version":"1.0.0"}],"version":"1.1.0"},"degraded":false,"environment":"local","hq_status":true,"modules":{"ai":true,"bricks":false,"woocommerce":true},"operator":true,"pending_approvals":0,"plugin":{"name":"Classic Monks Pro","version":"2.6.0-dev"},"read_only":["get-posts","get-site-snapshot","list-plugin-versions","get-http-status","get-error-log-since","verify-core-checksums","verify-plugin-checksums","list-post-types","get-post-by-id","get-terms","get-media","get-post-meta","list-revisions","get-acf-fields","get-users","get-comments","get-features","get-settings-schema","get-settings","list-ai-activity","list-pending-approvals","get-404-report","get-search-report","get-unused-media-report","get-login-security-report","get-2fa-report","list-products","get-store-overview","get-hq-status"],"scope":"full"}',0,'ok','Answered in 0.0 s.',1798533632,1,1798533632,'{"issuer":"http://127.0.0.1:10001","token_endpoint":"http://127.0.0.1:10001/wp-json/classic-monks/v1/oauth/token","revocation_endpoint":"http://127.0.0.1:10001/wp-json/classic-monks/v1/oauth/revoke","client_id":"cmc_test_2"}',1,NULL);
INSERT INTO sites VALUES(2,'http://127.0.0.1:10002','Test Site','classic_monks','http://127.0.0.1:10002/wp-json/classic-monks/v1/mcp','{"issuer":"http://127.0.0.1:10002/classic-monks/v1","token_endpoint":"http://127.0.0.1:10002/wp-json/classic-monks/v1/oauth/token","revocation_endpoint":"http://127.0.0.1:10002/wp-json/classic-monks/v1/oauth/revoke","client_id":"cmc_test_1"}',NULL,'7.1.3','8.4.26','2.6.0-dev','{"abilities":["get-posts","update-post","get-site-snapshot","list-plugin-versions","update-plugin","rollback-plugin","activate-plugin","deactivate-plugin","uninstall-plugin","set-plugin-auto-update","install-plugin","install-zip","get-http-status","get-error-log-since","verify-core-checksums","verify-plugin-checksums","list-post-types","get-post-by-id","get-terms","get-media","create-post","delete-post","import-media-from-url","get-post-meta","list-revisions","restore-revision","untrash-post","upload-media","update-media","replace-media","restore-replaced-media","trash-media","restore-media","get-acf-fields","update-acf-fields","get-users","create-user","update-user","delete-user","send-password-reset","get-comments","moderate-comment","reply-to-comment","create-login-link","get-features","update-features","get-settings-schema","get-settings","update-settings","list-ai-activity","undo-operation","list-pending-approvals","get-404-report","get-search-report","get-unused-media-report","get-login-security-report","get-2fa-report","list-products","get-store-overview","update-products","get-hq-status"],"approvals":true,"connector":{"hosts":[{"connector":"1.1.0","name":"Classic Monks Pro","version":"2.6.0-dev"},{"connector":"1.1.0","name":"WP Sites HQ","version":"1.0.0"}],"version":"1.1.0"},"degraded":false,"environment":"local","hq_status":true,"modules":{"ai":true,"bricks":false,"woocommerce":true},"operator":true,"pending_approvals":0,"plugin":{"name":"Classic Monks Pro","version":"2.6.0-dev"},"read_only":["get-posts","get-site-snapshot","list-plugin-versions","get-http-status","get-error-log-since","verify-core-checksums","verify-plugin-checksums","list-post-types","get-post-by-id","get-terms","get-media","get-post-meta","list-revisions","get-acf-fields","get-users","get-comments","get-features","get-settings-schema","get-settings","list-ai-activity","list-pending-approvals","get-404-report","get-search-report","get-unused-media-report","get-login-security-report","get-2fa-report","list-products","get-store-overview","get-hq-status"],"scope":"full"}',0,'ok','Answered in 0.0 s.',1798533632,NULL,1798533632,NULL,1,NULL);
INSERT INTO sites VALUES(3,'http://127.0.0.1:10003','Test Site','basic','http://127.0.0.1:10003/wp-json/',NULL,'admin','7.1.4','8.4.26',NULL,'{"activate_plugins":true,"edit_posts":true,"install_plugins":true,"manage_options":true,"roles":["administrator"],"user":"admin"}',0,'ok','Answered in 0.0 s.',1798533632,NULL,1798533632,NULL,2,NULL);
INSERT INTO sites VALUES(4,'http://127.0.0.1:10004','Test Site','classic_monks','http://127.0.0.1:10004/wp-json/classic-monks/v1/mcp','{"issuer":"http://127.0.0.1:10004","token_endpoint":"http://127.0.0.1:10004/wp-json/classic-monks/v1/oauth/token","revocation_endpoint":"http://127.0.0.1:10004/wp-json/classic-monks/v1/oauth/revoke","client_id":"cmc_test_1"}',NULL,'7.1.3','8.4.26','2.6.0-dev','{"abilities":["get-posts","update-post","get-site-snapshot","list-plugin-versions","update-plugin","rollback-plugin","activate-plugin","deactivate-plugin","uninstall-plugin","set-plugin-auto-update","install-plugin","install-zip","get-http-status","get-error-log-since","verify-core-checksums","verify-plugin-checksums","list-post-types","get-post-by-id","get-terms","get-media","create-post","delete-post","import-media-from-url","get-post-meta","list-revisions","restore-revision","untrash-post","upload-media","update-media","replace-media","restore-replaced-media","trash-media","restore-media","get-acf-fields","update-acf-fields","get-users","create-user","update-user","delete-user","send-password-reset","get-comments","moderate-comment","reply-to-comment","create-login-link","get-features","update-features","get-settings-schema","get-settings","update-settings","list-ai-activity","undo-operation","list-pending-approvals","get-404-report","get-search-report","get-unused-media-report","get-login-security-report","get-2fa-report","list-products","get-store-overview","update-products","get-hq-status"],"approvals":true,"connector":{"hosts":[{"connector":"1.1.0","name":"Classic Monks Pro","version":"2.6.0-dev"},{"connector":"1.1.0","name":"WP Sites HQ","version":"1.0.0"}],"version":"1.1.0"},"degraded":false,"environment":"local","hq_status":true,"modules":{"ai":true,"bricks":false,"woocommerce":true},"operator":true,"pending_approvals":0,"plugin":{"name":"Classic Monks Pro","version":"2.6.0-dev"},"read_only":["get-posts","get-site-snapshot","list-plugin-versions","get-http-status","get-error-log-since","verify-core-checksums","verify-plugin-checksums","list-post-types","get-post-by-id","get-terms","get-media","get-post-meta","list-revisions","get-acf-fields","get-users","get-comments","get-features","get-settings-schema","get-settings","list-ai-activity","list-pending-approvals","get-404-report","get-search-report","get-unused-media-report","get-login-security-report","get-2fa-report","list-products","get-store-overview","get-hq-status"],"scope":"full"}',1,'down','The site had an error answering. Try again in a minute.',1798533640,NULL,1798533632,NULL,NULL,NULL);
CREATE TABLE site_tags (
    site_id INTEGER NOT NULL REFERENCES sites (id) ON DELETE CASCADE,
    tag     TEXT NOT NULL COLLATE NOCASE,
    PRIMARY KEY (site_id, tag)
) STRICT;
INSERT INTO site_tags VALUES(1,'shop');
INSERT INTO site_tags VALUES(1,'Käse');
INSERT INTO site_tags VALUES(3,'shop');
CREATE TABLE site_notes (
    id       INTEGER PRIMARY KEY,
    site_id  INTEGER NOT NULL REFERENCES sites (id) ON DELETE CASCADE,
    body     TEXT NOT NULL,
    added_at INTEGER NOT NULL DEFAULT (unixepoch())
) STRICT;
INSERT INTO site_notes VALUES(1,1,unistr('Call Ana before a big update.\u000aShe is in from 9.'),1798533632);
INSERT INTO site_notes VALUES(2,3,'It''s the "old" host; moves in spring.',1798533632);
CREATE TABLE inventory (
    site_id    INTEGER PRIMARY KEY REFERENCES sites (id) ON DELETE CASCADE,
    snapshot   TEXT NOT NULL,
    fetched_at INTEGER NOT NULL DEFAULT (unixepoch())
) STRICT;
INSERT INTO inventory VALUES(1,'{"wordpress":"7.1.3","wordpress_update":null,"plugins":[{"id":"woocommerce/woocommerce.php","name":"WooCommerce","version":"10.3.0","active":true,"auto_update":false,"update":null}],"themes":[{"id":"twentytwentyfive","name":"Twenty Twenty-Five","version":"1.2","active":true,"auto_update":false,"update":null}],"translations":0,"updates_known":true,"needs_credentials":false}',1798533642);
INSERT INTO inventory VALUES(2,'{"wordpress":"7.1.3","wordpress_update":null,"plugins":[{"id":"woocommerce/woocommerce.php","name":"WooCommerce","version":"10.2.0","active":true,"auto_update":false,"update":"10.3.0"}],"themes":[{"id":"twentytwentyfive","name":"Twenty Twenty-Five","version":"1.2","active":true,"auto_update":false,"update":null}],"translations":0,"updates_known":true,"needs_credentials":false}',1798533642);
INSERT INTO inventory VALUES(3,'{"wordpress":"7.1.4","wordpress_update":null,"plugins":[{"id":"woocommerce/woocommerce.php","name":"WooCommerce","version":"10.2.0","active":true,"auto_update":null,"update":null}],"themes":[{"id":"twentytwentyfive","name":"Twenty Twenty-Five","version":"1.2","active":true,"auto_update":null,"update":null}],"translations":0,"updates_known":false,"needs_credentials":false}',1798533636);
INSERT INTO inventory VALUES(4,'{"wordpress":"7.1.3","wordpress_update":null,"plugins":[{"id":"woocommerce/woocommerce.php","name":"WooCommerce","version":"10.2.0","active":true,"auto_update":false,"update":"10.3.0"}],"themes":[{"id":"twentytwentyfive","name":"Twenty Twenty-Five","version":"1.2","active":true,"auto_update":false,"update":null}],"translations":0,"updates_known":true,"needs_credentials":false}',1798533638);
CREATE TABLE jobs (
    id          INTEGER PRIMARY KEY,
    title       TEXT NOT NULL,
    created_at  INTEGER NOT NULL DEFAULT (unixepoch()),
    finished_at INTEGER
, proposed_by TEXT NOT NULL DEFAULT 'human'
    CHECK (proposed_by IN ('human', 'agent')), confirmed_at INTEGER, declined_at INTEGER, agent_app TEXT) STRICT;
INSERT INTO jobs VALUES(1,'Update WooCommerce',1798533642,1798533642,'human',1798533642,NULL,NULL);
INSERT INTO jobs VALUES(2,'Update WooCommerce on staging',1798533642,1798533642,'human',1798533642,NULL,NULL);
INSERT INTO jobs VALUES(3,'Publish "Closed on Monday"',1798533642,1798533642,'human',1798533642,NULL,NULL);
INSERT INTO jobs VALUES(4,'Update WordPress on the bakery',1798533642,NULL,'agent',NULL,NULL,'Claude');
INSERT INTO jobs VALUES(5,'Update the bike shop',1798533642,1798533642,'agent',NULL,1798533642,'Cursor');
INSERT INTO jobs VALUES(6,'Nobody answered this one',1796805642,NULL,'agent',NULL,NULL,NULL);
INSERT INTO jobs VALUES(7,'Update everything',1798533643,NULL,'human',1798533643,NULL,NULL);
CREATE TABLE activity (
    id        INTEGER PRIMARY KEY,
    at        INTEGER NOT NULL DEFAULT (unixepoch()),
    -- human: the person in the app window; agent: an AI agent or script on the
    -- socket; agent_confirmed: an agent's plan that a person confirmed.
    actor     TEXT NOT NULL CHECK (actor IN ('human', 'agent', 'agent_confirmed')),
    -- Kept when the site is removed later, so the record still reads.
    site_id   INTEGER REFERENCES sites (id) ON DELETE SET NULL,
    site_name TEXT NOT NULL DEFAULT '',
    what      TEXT NOT NULL,
    outcome   TEXT NOT NULL CHECK (outcome IN ('done', 'failed', 'refused', 'waiting')),
    detail    TEXT NOT NULL DEFAULT ''
) STRICT;
INSERT INTO activity VALUES(1,1798533642,'human',1,'Test Site','Update WooCommerce','done','Updated. The site works after the update.');
INSERT INTO activity VALUES(2,1798533642,'human',2,'Test Site','Update WooCommerce','failed','The update could not be installed.');
INSERT INTO activity VALUES(3,1798533642,'human',1,'Test Site','Publish “Closed on Monday”','done','Published at http://127.0.0.1:10001/?p=101');
INSERT INTO activity VALUES(4,1798533642,'human',3,'Test Site','Publish “Closed on Monday”','done','Published at http://127.0.0.1:10003/?p=101');
INSERT INTO activity VALUES(5,1798533642,'agent',NULL,'','Proposed a plan: Update WordPress on the bakery','waiting','1 change on 1 site. Waiting for you to confirm it under AI.');
INSERT INTO activity VALUES(6,1798533642,'agent',NULL,'','Proposed a plan: Update the bike shop','waiting','1 change on 1 site. Waiting for you to confirm it under AI.');
INSERT INTO activity VALUES(7,1798533642,'human',NULL,'','Declined the plan: Update the bike shop','done','Proposed by an AI agent. Nothing changed.');
INSERT INTO activity VALUES(8,1798533642,'agent',NULL,'','Proposed a plan: Nobody answered this one','waiting','1 change on 1 site. Waiting for you to confirm it under AI.');
CREATE TABLE IF NOT EXISTS "job_items" (
    id        INTEGER PRIMARY KEY,
    job_id    INTEGER NOT NULL REFERENCES jobs (id) ON DELETE CASCADE,
    -- Kept when the site is removed later, so the record still reads.
    site_id   INTEGER REFERENCES sites (id) ON DELETE SET NULL,
    site_name TEXT NOT NULL,
    -- JSON `fleet::Action`.
    action    TEXT NOT NULL,
    label     TEXT NOT NULL,
    from_version TEXT,
    to_version   TEXT,
    state     TEXT NOT NULL DEFAULT 'waiting'
              CHECK (state IN ('waiting', 'running', 'done', 'failed', 'rolled_back')),
    message   TEXT NOT NULL DEFAULT ''
) STRICT;
INSERT INTO job_items VALUES(1,1,1,'Test Site','{"do":"update_plugin","plugin":"woocommerce/woocommerce.php"}','Update WooCommerce','10.2.0','10.3.0','done','Updated. The site works after the update.');
INSERT INTO job_items VALUES(2,2,2,'Test Site','{"do":"update_plugin","plugin":"woocommerce/woocommerce.php"}','Update WooCommerce','10.2.0','10.3.0','failed','The update could not be installed.');
INSERT INTO job_items VALUES(3,3,1,'Test Site','{"do":"publish_post","post_type":"post","title":"Closed on Monday","body":"<p>We''re closed.</p>","status":"publish"}','Publish “Closed on Monday”',NULL,NULL,'done','Published at http://127.0.0.1:10001/?p=101');
INSERT INTO job_items VALUES(4,3,3,'Test Site','{"do":"publish_post","post_type":"post","title":"Closed on Monday","body":"<p>We''re closed.</p>","status":"publish"}','Publish “Closed on Monday”',NULL,NULL,'done','Published at http://127.0.0.1:10003/?p=101');
INSERT INTO job_items VALUES(5,4,1,'Test Site','{"do":"update_core"}','Update WordPress','7.1.3',NULL,'waiting','');
INSERT INTO job_items VALUES(6,5,3,'Test Site','{"do":"update_core"}','Update WordPress','7.1.4',NULL,'waiting','');
INSERT INTO job_items VALUES(7,6,3,'Test Site','{"do":"update_core"}','Update WordPress','7.1.4',NULL,'waiting','');
INSERT INTO job_items VALUES(8,7,3,'Test Site','{"do":"deactivate_plugin","plugin":"woocommerce/woocommerce.php"}','Deactivate WooCommerce',NULL,NULL,'running','');
INSERT INTO job_items VALUES(9,7,3,'Test Site','{"do":"update_core"}','Update WordPress','7.1.4',NULL,'waiting','');
INSERT INTO job_items VALUES(10,7,1,'Test Site','{"do":"update_plugin","plugin":"woocommerce/woocommerce.php"}','Update WooCommerce','10.3.0',NULL,'running','');
CREATE TABLE lookups (
    key        TEXT PRIMARY KEY,
    fetched_at INTEGER NOT NULL,
    body       TEXT NOT NULL
) STRICT;
INSERT INTO lookups VALUES('core/7.1.3',1798533634,'{"name":null,"vulnerability":null}');
INSERT INTO lookups VALUES('plugin/woocommerce',1798533634,'{"closed":0,"latest":"1","name":"WooCommerce","vulnerability":[{"name":"WooCommerce < 10.3","operator":{"max_operator":"lt","max_version":"10.3.0","unfixed":"0"},"source":[{"id":"CVE-0000-1","link":"https://example.com/hole","name":"Made up"}]}]}');
INSERT INTO lookups VALUES('theme/twentytwentyfive',1798533634,'{"name":null,"vulnerability":null}');
INSERT INTO lookups VALUES('core/7.1.4',1798533638,'{"name":null,"vulnerability":null}');
CREATE TABLE security (
    site_id    INTEGER PRIMARY KEY REFERENCES sites (id) ON DELETE CASCADE,
    checked_at INTEGER NOT NULL,
    report     TEXT NOT NULL
) STRICT;
INSERT INTO security VALUES(1,1798533634,'{"site_id":1,"checked_at":1798533634,"vulnerabilities":[{"kind":"plugin","id":"woocommerce/woocommerce.php","name":"WooCommerce","installed":"10.2.0","title":"Made up","severity":null,"fixed_in":"10.3.0","link":"https://example.com/hole"}],"abandoned":[{"id":"woocommerce/woocommerce.php","name":"WooCommerce","version":"10.2.0","last_updated":1,"closed":false,"reason":null}],"checksums":{"checked":2,"not_verifiable":[],"changed":[]},"notes":[]}');
INSERT INTO security VALUES(2,1798533636,'{"site_id":2,"checked_at":1798533636,"vulnerabilities":[{"kind":"plugin","id":"woocommerce/woocommerce.php","name":"WooCommerce","installed":"10.2.0","title":"Made up","severity":null,"fixed_in":"10.3.0","link":"https://example.com/hole"}],"abandoned":[{"id":"woocommerce/woocommerce.php","name":"WooCommerce","version":"10.2.0","last_updated":1,"closed":false,"reason":null}],"checksums":{"checked":2,"not_verifiable":[],"changed":[]},"notes":[]}');
INSERT INTO security VALUES(3,1798533638,'{"site_id":3,"checked_at":1798533638,"vulnerabilities":[{"kind":"plugin","id":"woocommerce/woocommerce.php","name":"WooCommerce","installed":"10.2.0","title":"Made up","severity":null,"fixed_in":"10.3.0","link":"https://example.com/hole"}],"abandoned":[{"id":"woocommerce/woocommerce.php","name":"WooCommerce","version":"10.2.0","last_updated":1,"closed":false,"reason":null}],"checksums":null,"notes":["Checksums need the WP Sites HQ plugin, Classic Monks or Classic Monks Pro on the site."]}');
INSERT INTO security VALUES(4,1798533639,'{"site_id":4,"checked_at":1798533639,"vulnerabilities":[{"kind":"plugin","id":"woocommerce/woocommerce.php","name":"WooCommerce","installed":"10.2.0","title":"Made up","severity":null,"fixed_in":"10.3.0","link":"https://example.com/hole"}],"abandoned":[{"id":"woocommerce/woocommerce.php","name":"WooCommerce","version":"10.2.0","last_updated":1,"closed":false,"reason":null}],"checksums":{"checked":2,"not_verifiable":[],"changed":[]},"notes":[]}');
CREATE TABLE uptime (
    site_id INTEGER NOT NULL REFERENCES sites (id) ON DELETE CASCADE,
    at      INTEGER NOT NULL DEFAULT (unixepoch()),
    up      INTEGER NOT NULL,
    status  INTEGER NOT NULL,
    ms      INTEGER NOT NULL,
    error   TEXT NOT NULL DEFAULT ''
) STRICT;
INSERT INTO uptime VALUES(1,1798533634,1,200,1,'');
INSERT INTO uptime VALUES(2,1798533636,1,200,2,'');
INSERT INTO uptime VALUES(3,1798533638,1,200,1,'');
INSERT INTO uptime VALUES(4,1798533639,1,200,1,'');
INSERT INTO uptime VALUES(4,1798533639,0,503,0,'The home page answered 503.');
INSERT INTO uptime VALUES(1,1798360842,1,200,80,'');
INSERT INTO uptime VALUES(1,1798361142,1,200,81,'');
INSERT INTO uptime VALUES(1,1798361442,1,200,82,'');
INSERT INTO uptime VALUES(1,1798361742,1,200,83,'');
INSERT INTO uptime VALUES(1,1798362042,1,200,84,'');
INSERT INTO uptime VALUES(1,1798362342,1,200,85,'');
INSERT INTO uptime VALUES(1,1798362642,1,200,86,'');
INSERT INTO uptime VALUES(1,1798362942,1,200,87,'');
INSERT INTO uptime VALUES(1,1798363242,1,200,88,'');
INSERT INTO uptime VALUES(1,1798363542,1,200,89,'');
INSERT INTO uptime VALUES(1,1798363842,1,200,90,'');
INSERT INTO uptime VALUES(1,1798364142,1,200,91,'');
INSERT INTO uptime VALUES(1,1798364442,1,200,92,'');
INSERT INTO uptime VALUES(1,1798364742,1,200,93,'');
INSERT INTO uptime VALUES(1,1798365042,1,200,94,'');
INSERT INTO uptime VALUES(1,1798365342,1,200,95,'');
INSERT INTO uptime VALUES(1,1798365642,1,200,96,'');
INSERT INTO uptime VALUES(1,1798365942,1,200,97,'');
INSERT INTO uptime VALUES(1,1798366242,1,200,98,'');
INSERT INTO uptime VALUES(1,1798366542,1,200,99,'');
INSERT INTO uptime VALUES(1,1798366842,1,200,100,'');
INSERT INTO uptime VALUES(1,1798367142,1,200,101,'');
INSERT INTO uptime VALUES(1,1798367442,1,200,102,'');
INSERT INTO uptime VALUES(1,1798367742,1,200,103,'');
INSERT INTO uptime VALUES(1,1798368042,1,200,104,'');
INSERT INTO uptime VALUES(1,1798368342,1,200,105,'');
INSERT INTO uptime VALUES(1,1798368642,1,200,106,'');
INSERT INTO uptime VALUES(1,1798368942,1,200,107,'');
INSERT INTO uptime VALUES(1,1798369242,1,200,108,'');
INSERT INTO uptime VALUES(1,1798369542,1,200,109,'');
INSERT INTO uptime VALUES(1,1798369842,1,200,110,'');
INSERT INTO uptime VALUES(1,1798370142,1,200,111,'');
INSERT INTO uptime VALUES(1,1798370442,1,200,112,'');
INSERT INTO uptime VALUES(1,1798370742,1,200,113,'');
INSERT INTO uptime VALUES(1,1798371042,1,200,114,'');
INSERT INTO uptime VALUES(1,1798371342,1,200,115,'');
INSERT INTO uptime VALUES(1,1798371642,1,200,116,'');
INSERT INTO uptime VALUES(1,1798371942,1,200,117,'');
INSERT INTO uptime VALUES(1,1798372242,1,200,118,'');
INSERT INTO uptime VALUES(1,1798372542,1,200,119,'');
INSERT INTO uptime VALUES(1,1798372842,1,200,80,'');
INSERT INTO uptime VALUES(1,1798373142,1,200,81,'');
INSERT INTO uptime VALUES(1,1798373442,1,200,82,'');
INSERT INTO uptime VALUES(1,1798373742,1,200,83,'');
INSERT INTO uptime VALUES(1,1798374042,1,200,84,'');
INSERT INTO uptime VALUES(1,1798374342,1,200,85,'');
INSERT INTO uptime VALUES(1,1798374642,1,200,86,'');
INSERT INTO uptime VALUES(1,1798374942,1,200,87,'');
INSERT INTO uptime VALUES(1,1798375242,1,200,88,'');
INSERT INTO uptime VALUES(1,1798375542,1,200,89,'');
INSERT INTO uptime VALUES(1,1798375842,1,200,90,'');
INSERT INTO uptime VALUES(1,1798376142,1,200,91,'');
INSERT INTO uptime VALUES(1,1798376442,1,200,92,'');
INSERT INTO uptime VALUES(1,1798376742,1,200,93,'');
INSERT INTO uptime VALUES(1,1798377042,1,200,94,'');
INSERT INTO uptime VALUES(1,1798377342,1,200,95,'');
INSERT INTO uptime VALUES(1,1798377642,1,200,96,'');
INSERT INTO uptime VALUES(1,1798377942,1,200,97,'');
INSERT INTO uptime VALUES(1,1798378242,1,200,98,'');
INSERT INTO uptime VALUES(1,1798378542,1,200,99,'');
INSERT INTO uptime VALUES(1,1798378842,1,200,100,'');
INSERT INTO uptime VALUES(1,1798379142,1,200,101,'');
INSERT INTO uptime VALUES(1,1798379442,1,200,102,'');
INSERT INTO uptime VALUES(1,1798379742,1,200,103,'');
INSERT INTO uptime VALUES(1,1798380042,1,200,104,'');
INSERT INTO uptime VALUES(1,1798380342,1,200,105,'');
INSERT INTO uptime VALUES(1,1798380642,1,200,106,'');
INSERT INTO uptime VALUES(1,1798380942,1,200,107,'');
INSERT INTO uptime VALUES(1,1798381242,1,200,108,'');
INSERT INTO uptime VALUES(1,1798381542,1,200,109,'');
INSERT INTO uptime VALUES(1,1798381842,1,200,110,'');
INSERT INTO uptime VALUES(1,1798382142,1,200,111,'');
INSERT INTO uptime VALUES(1,1798382442,1,200,112,'');
INSERT INTO uptime VALUES(1,1798382742,1,200,113,'');
INSERT INTO uptime VALUES(1,1798383042,1,200,114,'');
INSERT INTO uptime VALUES(1,1798383342,1,200,115,'');
INSERT INTO uptime VALUES(1,1798383642,1,200,116,'');
INSERT INTO uptime VALUES(1,1798383942,1,200,117,'');
INSERT INTO uptime VALUES(1,1798384242,1,200,118,'');
INSERT INTO uptime VALUES(1,1798384542,1,200,119,'');
INSERT INTO uptime VALUES(1,1798384842,1,200,80,'');
INSERT INTO uptime VALUES(1,1798385142,1,200,81,'');
INSERT INTO uptime VALUES(1,1798385442,1,200,82,'');
INSERT INTO uptime VALUES(1,1798385742,1,200,83,'');
INSERT INTO uptime VALUES(1,1798386042,1,200,84,'');
INSERT INTO uptime VALUES(1,1798386342,1,200,85,'');
INSERT INTO uptime VALUES(1,1798386642,1,200,86,'');
INSERT INTO uptime VALUES(1,1798386942,1,200,87,'');
INSERT INTO uptime VALUES(1,1798387242,1,200,88,'');
INSERT INTO uptime VALUES(1,1798387542,1,200,89,'');
INSERT INTO uptime VALUES(1,1798387842,1,200,90,'');
INSERT INTO uptime VALUES(1,1798388142,1,200,91,'');
INSERT INTO uptime VALUES(1,1798388442,1,200,92,'');
INSERT INTO uptime VALUES(1,1798388742,1,200,93,'');
INSERT INTO uptime VALUES(1,1798389042,1,200,94,'');
INSERT INTO uptime VALUES(1,1798389342,1,200,95,'');
INSERT INTO uptime VALUES(1,1798389642,1,200,96,'');
INSERT INTO uptime VALUES(1,1798389942,1,200,97,'');
INSERT INTO uptime VALUES(1,1798390242,1,200,98,'');
INSERT INTO uptime VALUES(1,1798390542,1,200,99,'');
INSERT INTO uptime VALUES(1,1798414842,1,200,100,'');
INSERT INTO uptime VALUES(1,1798415142,1,200,101,'');
INSERT INTO uptime VALUES(1,1798415442,1,200,102,'');
INSERT INTO uptime VALUES(1,1798415742,1,200,103,'');
INSERT INTO uptime VALUES(1,1798416042,1,200,104,'');
INSERT INTO uptime VALUES(1,1798416342,1,200,105,'');
INSERT INTO uptime VALUES(1,1798416642,1,200,106,'');
INSERT INTO uptime VALUES(1,1798416942,1,200,107,'');
INSERT INTO uptime VALUES(1,1798417242,1,200,108,'');
INSERT INTO uptime VALUES(1,1798417542,1,200,109,'');
INSERT INTO uptime VALUES(1,1798417842,1,200,110,'');
INSERT INTO uptime VALUES(1,1798418142,1,200,111,'');
INSERT INTO uptime VALUES(1,1798418442,1,200,112,'');
INSERT INTO uptime VALUES(1,1798418742,1,200,113,'');
INSERT INTO uptime VALUES(1,1798419042,1,200,114,'');
INSERT INTO uptime VALUES(1,1798419342,1,200,115,'');
INSERT INTO uptime VALUES(1,1798419642,1,200,116,'');
INSERT INTO uptime VALUES(1,1798419942,1,200,117,'');
INSERT INTO uptime VALUES(1,1798420242,1,200,118,'');
INSERT INTO uptime VALUES(1,1798420542,1,200,119,'');
INSERT INTO uptime VALUES(1,1798420842,1,200,80,'');
INSERT INTO uptime VALUES(1,1798421142,1,200,81,'');
INSERT INTO uptime VALUES(1,1798421442,1,200,82,'');
INSERT INTO uptime VALUES(1,1798421742,1,200,83,'');
INSERT INTO uptime VALUES(1,1798422042,1,200,84,'');
INSERT INTO uptime VALUES(1,1798422342,1,200,85,'');
INSERT INTO uptime VALUES(1,1798422642,1,200,86,'');
INSERT INTO uptime VALUES(1,1798422942,1,200,87,'');
INSERT INTO uptime VALUES(1,1798423242,1,200,88,'');
INSERT INTO uptime VALUES(1,1798423542,1,200,89,'');
INSERT INTO uptime VALUES(1,1798423842,1,200,90,'');
INSERT INTO uptime VALUES(1,1798424142,1,200,91,'');
INSERT INTO uptime VALUES(1,1798424442,1,200,92,'');
INSERT INTO uptime VALUES(1,1798424742,1,200,93,'');
INSERT INTO uptime VALUES(1,1798425042,1,200,94,'');
INSERT INTO uptime VALUES(1,1798425342,1,200,95,'');
INSERT INTO uptime VALUES(1,1798425642,1,200,96,'');
INSERT INTO uptime VALUES(1,1798425942,1,200,97,'');
INSERT INTO uptime VALUES(1,1798426242,1,200,98,'');
INSERT INTO uptime VALUES(1,1798426542,1,200,99,'');
INSERT INTO uptime VALUES(1,1798426842,1,200,100,'');
INSERT INTO uptime VALUES(1,1798427142,1,200,101,'');
INSERT INTO uptime VALUES(1,1798427442,1,200,102,'');
INSERT INTO uptime VALUES(1,1798427742,1,200,103,'');
INSERT INTO uptime VALUES(1,1798428042,1,200,104,'');
INSERT INTO uptime VALUES(1,1798428342,1,200,105,'');
INSERT INTO uptime VALUES(1,1798428642,1,200,106,'');
INSERT INTO uptime VALUES(1,1798428942,1,200,107,'');
INSERT INTO uptime VALUES(1,1798429242,1,200,108,'');
INSERT INTO uptime VALUES(1,1798429542,1,200,109,'');
INSERT INTO uptime VALUES(1,1798429842,1,200,110,'');
INSERT INTO uptime VALUES(1,1798430142,1,200,111,'');
INSERT INTO uptime VALUES(1,1798430442,1,200,112,'');
INSERT INTO uptime VALUES(1,1798430742,1,200,113,'');
INSERT INTO uptime VALUES(1,1798431042,1,200,114,'');
INSERT INTO uptime VALUES(1,1798431342,1,200,115,'');
INSERT INTO uptime VALUES(1,1798431642,1,200,116,'');
INSERT INTO uptime VALUES(1,1798431942,1,200,117,'');
INSERT INTO uptime VALUES(1,1798432242,1,200,118,'');
INSERT INTO uptime VALUES(1,1798432542,1,200,119,'');
INSERT INTO uptime VALUES(1,1798432842,1,200,80,'');
INSERT INTO uptime VALUES(1,1798433142,1,200,81,'');
INSERT INTO uptime VALUES(1,1798433442,1,200,82,'');
INSERT INTO uptime VALUES(1,1798433742,1,200,83,'');
INSERT INTO uptime VALUES(1,1798434042,1,200,84,'');
INSERT INTO uptime VALUES(1,1798434342,1,200,85,'');
INSERT INTO uptime VALUES(1,1798434642,1,200,86,'');
INSERT INTO uptime VALUES(1,1798434942,1,200,87,'');
INSERT INTO uptime VALUES(1,1798435242,1,200,88,'');
INSERT INTO uptime VALUES(1,1798435542,1,200,89,'');
INSERT INTO uptime VALUES(1,1798435842,1,200,90,'');
INSERT INTO uptime VALUES(1,1798436142,1,200,91,'');
INSERT INTO uptime VALUES(1,1798436442,1,200,92,'');
INSERT INTO uptime VALUES(1,1798436742,1,200,93,'');
INSERT INTO uptime VALUES(1,1798437042,1,200,94,'');
INSERT INTO uptime VALUES(1,1798437342,1,200,95,'');
INSERT INTO uptime VALUES(1,1798437642,1,200,96,'');
INSERT INTO uptime VALUES(1,1798437942,1,200,97,'');
INSERT INTO uptime VALUES(1,1798438242,1,200,98,'');
INSERT INTO uptime VALUES(1,1798438542,1,200,99,'');
INSERT INTO uptime VALUES(1,1798438842,1,200,100,'');
INSERT INTO uptime VALUES(1,1798439142,1,200,101,'');
INSERT INTO uptime VALUES(1,1798439442,1,200,102,'');
INSERT INTO uptime VALUES(1,1798439743,1,200,103,'');
INSERT INTO uptime VALUES(1,1798440043,1,200,104,'');
INSERT INTO uptime VALUES(1,1798440343,1,200,105,'');
INSERT INTO uptime VALUES(1,1798440643,1,200,106,'');
INSERT INTO uptime VALUES(1,1798440943,1,200,107,'');
INSERT INTO uptime VALUES(1,1798441243,1,200,108,'');
INSERT INTO uptime VALUES(1,1798441543,1,200,109,'');
INSERT INTO uptime VALUES(1,1798441843,1,200,110,'');
INSERT INTO uptime VALUES(1,1798442143,1,200,111,'');
INSERT INTO uptime VALUES(1,1798442443,1,200,112,'');
INSERT INTO uptime VALUES(1,1798442743,1,200,113,'');
INSERT INTO uptime VALUES(1,1798443043,1,200,114,'');
INSERT INTO uptime VALUES(1,1798443343,1,200,115,'');
INSERT INTO uptime VALUES(1,1798443643,1,200,116,'');
INSERT INTO uptime VALUES(1,1798443943,1,200,117,'');
INSERT INTO uptime VALUES(1,1798444243,1,200,118,'');
INSERT INTO uptime VALUES(1,1798444543,1,200,119,'');
INSERT INTO uptime VALUES(1,1798444843,1,200,80,'');
INSERT INTO uptime VALUES(1,1798445143,1,200,81,'');
INSERT INTO uptime VALUES(1,1798445443,1,200,82,'');
INSERT INTO uptime VALUES(1,1798445743,1,200,83,'');
INSERT INTO uptime VALUES(1,1798446043,1,200,84,'');
INSERT INTO uptime VALUES(1,1798446343,1,200,85,'');
INSERT INTO uptime VALUES(1,1798446643,1,200,86,'');
INSERT INTO uptime VALUES(1,1798446943,1,200,87,'');
INSERT INTO uptime VALUES(1,1798447243,1,200,88,'');
INSERT INTO uptime VALUES(1,1798447543,1,200,89,'');
INSERT INTO uptime VALUES(1,1798447843,1,200,90,'');
INSERT INTO uptime VALUES(1,1798448143,1,200,91,'');
INSERT INTO uptime VALUES(1,1798448443,1,200,92,'');
INSERT INTO uptime VALUES(1,1798448743,1,200,93,'');
INSERT INTO uptime VALUES(1,1798449043,1,200,94,'');
INSERT INTO uptime VALUES(1,1798449343,1,200,95,'');
INSERT INTO uptime VALUES(1,1798449643,1,200,96,'');
INSERT INTO uptime VALUES(1,1798449943,1,200,97,'');
INSERT INTO uptime VALUES(1,1798450243,1,200,98,'');
INSERT INTO uptime VALUES(1,1798450543,1,200,99,'');
INSERT INTO uptime VALUES(1,1798450843,0,503,100,'The home page answered 503.');
INSERT INTO uptime VALUES(1,1798451143,0,503,101,'The home page answered 503.');
INSERT INTO uptime VALUES(1,1798451443,0,503,102,'The home page answered 503.');
INSERT INTO uptime VALUES(1,1798451743,1,200,103,'');
INSERT INTO uptime VALUES(1,1798452043,1,200,104,'');
INSERT INTO uptime VALUES(1,1798452343,1,200,105,'');
INSERT INTO uptime VALUES(1,1798452643,1,200,106,'');
INSERT INTO uptime VALUES(1,1798452943,1,200,107,'');
INSERT INTO uptime VALUES(1,1798453243,1,200,108,'');
INSERT INTO uptime VALUES(1,1798453543,1,200,109,'');
INSERT INTO uptime VALUES(1,1798453843,1,200,110,'');
INSERT INTO uptime VALUES(1,1798454143,1,200,111,'');
INSERT INTO uptime VALUES(1,1798454443,1,200,112,'');
INSERT INTO uptime VALUES(1,1798454743,1,200,113,'');
INSERT INTO uptime VALUES(1,1798455043,1,200,114,'');
INSERT INTO uptime VALUES(1,1798455343,1,200,115,'');
INSERT INTO uptime VALUES(1,1798455643,1,200,116,'');
INSERT INTO uptime VALUES(1,1798455943,1,200,117,'');
INSERT INTO uptime VALUES(1,1798456243,1,200,118,'');
INSERT INTO uptime VALUES(1,1798456543,1,200,119,'');
INSERT INTO uptime VALUES(1,1798456843,1,200,80,'');
INSERT INTO uptime VALUES(1,1798457143,1,200,81,'');
INSERT INTO uptime VALUES(1,1798457443,1,200,82,'');
INSERT INTO uptime VALUES(1,1798457743,1,200,83,'');
INSERT INTO uptime VALUES(1,1798458043,1,200,84,'');
INSERT INTO uptime VALUES(1,1798458343,1,200,85,'');
INSERT INTO uptime VALUES(1,1798458643,1,200,86,'');
INSERT INTO uptime VALUES(1,1798458943,1,200,87,'');
INSERT INTO uptime VALUES(1,1798459243,1,200,88,'');
INSERT INTO uptime VALUES(1,1798459543,1,200,89,'');
INSERT INTO uptime VALUES(1,1798459843,1,200,90,'');
INSERT INTO uptime VALUES(1,1798460143,1,200,91,'');
INSERT INTO uptime VALUES(1,1798460443,1,200,92,'');
INSERT INTO uptime VALUES(1,1798460743,1,200,93,'');
INSERT INTO uptime VALUES(1,1798461043,1,200,94,'');
INSERT INTO uptime VALUES(1,1798461343,1,200,95,'');
INSERT INTO uptime VALUES(1,1798461643,1,200,96,'');
INSERT INTO uptime VALUES(1,1798461943,1,200,97,'');
INSERT INTO uptime VALUES(1,1798462243,1,200,98,'');
INSERT INTO uptime VALUES(1,1798462543,1,200,99,'');
INSERT INTO uptime VALUES(1,1798462843,1,200,100,'');
INSERT INTO uptime VALUES(1,1798463143,1,200,101,'');
INSERT INTO uptime VALUES(1,1798463443,1,200,102,'');
INSERT INTO uptime VALUES(1,1798463743,1,200,103,'');
INSERT INTO uptime VALUES(1,1798464043,1,200,104,'');
INSERT INTO uptime VALUES(1,1798464343,1,200,105,'');
INSERT INTO uptime VALUES(1,1798464643,1,200,106,'');
INSERT INTO uptime VALUES(1,1798464943,1,200,107,'');
INSERT INTO uptime VALUES(1,1798465243,1,200,108,'');
INSERT INTO uptime VALUES(1,1798465543,1,200,109,'');
INSERT INTO uptime VALUES(1,1798465843,1,200,110,'');
INSERT INTO uptime VALUES(1,1798466143,1,200,111,'');
INSERT INTO uptime VALUES(1,1798466443,1,200,112,'');
INSERT INTO uptime VALUES(1,1798466743,1,200,113,'');
INSERT INTO uptime VALUES(1,1798467043,1,200,114,'');
INSERT INTO uptime VALUES(1,1798467343,1,200,115,'');
INSERT INTO uptime VALUES(1,1798467643,1,200,116,'');
INSERT INTO uptime VALUES(1,1798467943,1,200,117,'');
INSERT INTO uptime VALUES(1,1798468243,1,200,118,'');
INSERT INTO uptime VALUES(1,1798468543,1,200,119,'');
INSERT INTO uptime VALUES(1,1798468843,1,200,80,'');
INSERT INTO uptime VALUES(1,1798469143,1,200,81,'');
INSERT INTO uptime VALUES(1,1798469443,1,200,82,'');
INSERT INTO uptime VALUES(1,1798469743,1,200,83,'');
INSERT INTO uptime VALUES(1,1798470043,1,200,84,'');
INSERT INTO uptime VALUES(1,1798470343,1,200,85,'');
INSERT INTO uptime VALUES(1,1798470643,1,200,86,'');
INSERT INTO uptime VALUES(1,1798470943,1,200,87,'');
INSERT INTO uptime VALUES(1,1798471243,1,200,88,'');
INSERT INTO uptime VALUES(1,1798471543,1,200,89,'');
INSERT INTO uptime VALUES(1,1798471843,1,200,90,'');
INSERT INTO uptime VALUES(1,1798472143,1,200,91,'');
INSERT INTO uptime VALUES(1,1798472443,1,200,92,'');
INSERT INTO uptime VALUES(1,1798472743,1,200,93,'');
INSERT INTO uptime VALUES(1,1798473043,1,200,94,'');
INSERT INTO uptime VALUES(1,1798473343,1,200,95,'');
INSERT INTO uptime VALUES(1,1798473643,1,200,96,'');
INSERT INTO uptime VALUES(1,1798473943,1,200,97,'');
INSERT INTO uptime VALUES(1,1798474243,1,200,98,'');
INSERT INTO uptime VALUES(1,1798474543,1,200,99,'');
INSERT INTO uptime VALUES(1,1798474843,1,200,100,'');
INSERT INTO uptime VALUES(1,1798475143,1,200,101,'');
INSERT INTO uptime VALUES(1,1798475443,1,200,102,'');
INSERT INTO uptime VALUES(1,1798475743,1,200,103,'');
INSERT INTO uptime VALUES(1,1798476043,1,200,104,'');
INSERT INTO uptime VALUES(1,1798476343,1,200,105,'');
INSERT INTO uptime VALUES(1,1798476643,1,200,106,'');
INSERT INTO uptime VALUES(1,1798476943,1,200,107,'');
INSERT INTO uptime VALUES(1,1798477243,1,200,108,'');
INSERT INTO uptime VALUES(1,1798477543,1,200,109,'');
INSERT INTO uptime VALUES(1,1798477843,1,200,110,'');
INSERT INTO uptime VALUES(1,1798478143,1,200,111,'');
INSERT INTO uptime VALUES(1,1798478443,1,200,112,'');
INSERT INTO uptime VALUES(1,1798478743,1,200,113,'');
INSERT INTO uptime VALUES(1,1798479043,1,200,114,'');
INSERT INTO uptime VALUES(1,1798479343,1,200,115,'');
INSERT INTO uptime VALUES(1,1798479643,1,200,116,'');
INSERT INTO uptime VALUES(1,1798479943,1,200,117,'');
INSERT INTO uptime VALUES(1,1798480243,1,200,118,'');
INSERT INTO uptime VALUES(1,1798480543,1,200,119,'');
INSERT INTO uptime VALUES(1,1798480843,1,200,80,'');
INSERT INTO uptime VALUES(1,1798481143,1,200,81,'');
INSERT INTO uptime VALUES(1,1798481443,1,200,82,'');
INSERT INTO uptime VALUES(1,1798481743,1,200,83,'');
INSERT INTO uptime VALUES(1,1798482043,1,200,84,'');
INSERT INTO uptime VALUES(1,1798482343,1,200,85,'');
INSERT INTO uptime VALUES(1,1798482643,1,200,86,'');
INSERT INTO uptime VALUES(1,1798482943,1,200,87,'');
INSERT INTO uptime VALUES(1,1798483243,1,200,88,'');
INSERT INTO uptime VALUES(1,1798483543,1,200,89,'');
INSERT INTO uptime VALUES(1,1798483843,1,200,90,'');
INSERT INTO uptime VALUES(1,1798484143,1,200,91,'');
INSERT INTO uptime VALUES(1,1798484443,1,200,92,'');
INSERT INTO uptime VALUES(1,1798484743,1,200,93,'');
INSERT INTO uptime VALUES(1,1798485043,1,200,94,'');
INSERT INTO uptime VALUES(1,1798485343,1,200,95,'');
INSERT INTO uptime VALUES(1,1798485643,1,200,96,'');
INSERT INTO uptime VALUES(1,1798485943,1,200,97,'');
INSERT INTO uptime VALUES(1,1798486243,1,200,98,'');
INSERT INTO uptime VALUES(1,1798486543,1,200,99,'');
INSERT INTO uptime VALUES(1,1798486843,1,200,100,'');
INSERT INTO uptime VALUES(1,1798487143,1,200,101,'');
INSERT INTO uptime VALUES(1,1798487443,1,200,102,'');
INSERT INTO uptime VALUES(1,1798487743,1,200,103,'');
INSERT INTO uptime VALUES(1,1798488043,1,200,104,'');
INSERT INTO uptime VALUES(1,1798488343,1,200,105,'');
INSERT INTO uptime VALUES(1,1798488643,1,200,106,'');
INSERT INTO uptime VALUES(1,1798488943,1,200,107,'');
INSERT INTO uptime VALUES(1,1798489243,1,200,108,'');
INSERT INTO uptime VALUES(1,1798489543,1,200,109,'');
INSERT INTO uptime VALUES(1,1798489843,1,200,110,'');
INSERT INTO uptime VALUES(1,1798490143,1,200,111,'');
INSERT INTO uptime VALUES(1,1798490443,1,200,112,'');
INSERT INTO uptime VALUES(1,1798490743,1,200,113,'');
INSERT INTO uptime VALUES(1,1798491043,1,200,114,'');
INSERT INTO uptime VALUES(1,1798491343,1,200,115,'');
INSERT INTO uptime VALUES(1,1798491643,1,200,116,'');
INSERT INTO uptime VALUES(1,1798491943,1,200,117,'');
INSERT INTO uptime VALUES(1,1798492243,1,200,118,'');
INSERT INTO uptime VALUES(1,1798492543,1,200,119,'');
INSERT INTO uptime VALUES(1,1798492843,1,200,80,'');
INSERT INTO uptime VALUES(1,1798493143,1,200,81,'');
INSERT INTO uptime VALUES(1,1798493443,1,200,82,'');
INSERT INTO uptime VALUES(1,1798493743,1,200,83,'');
INSERT INTO uptime VALUES(1,1798494043,1,200,84,'');
INSERT INTO uptime VALUES(1,1798494343,1,200,85,'');
INSERT INTO uptime VALUES(1,1798494643,1,200,86,'');
INSERT INTO uptime VALUES(1,1798494943,1,200,87,'');
INSERT INTO uptime VALUES(1,1798495243,1,200,88,'');
INSERT INTO uptime VALUES(1,1798495543,1,200,89,'');
INSERT INTO uptime VALUES(1,1798495843,1,200,90,'');
INSERT INTO uptime VALUES(1,1798496143,1,200,91,'');
INSERT INTO uptime VALUES(1,1798496443,1,200,92,'');
INSERT INTO uptime VALUES(1,1798496743,1,200,93,'');
INSERT INTO uptime VALUES(1,1798497043,1,200,94,'');
INSERT INTO uptime VALUES(1,1798497343,1,200,95,'');
INSERT INTO uptime VALUES(1,1798497643,1,200,96,'');
INSERT INTO uptime VALUES(1,1798497943,1,200,97,'');
INSERT INTO uptime VALUES(1,1798498243,1,200,98,'');
INSERT INTO uptime VALUES(1,1798498543,1,200,99,'');
INSERT INTO uptime VALUES(1,1798498843,1,200,100,'');
INSERT INTO uptime VALUES(1,1798499143,1,200,101,'');
INSERT INTO uptime VALUES(1,1798499443,1,200,102,'');
INSERT INTO uptime VALUES(1,1798499743,1,200,103,'');
INSERT INTO uptime VALUES(1,1798500043,1,200,104,'');
INSERT INTO uptime VALUES(1,1798500343,1,200,105,'');
INSERT INTO uptime VALUES(1,1798500643,1,200,106,'');
INSERT INTO uptime VALUES(1,1798500943,1,200,107,'');
INSERT INTO uptime VALUES(1,1798501243,1,200,108,'');
INSERT INTO uptime VALUES(1,1798501543,1,200,109,'');
INSERT INTO uptime VALUES(1,1798501843,1,200,110,'');
INSERT INTO uptime VALUES(1,1798502143,1,200,111,'');
INSERT INTO uptime VALUES(1,1798502443,1,200,112,'');
INSERT INTO uptime VALUES(1,1798502743,1,200,113,'');
INSERT INTO uptime VALUES(1,1798503043,1,200,114,'');
INSERT INTO uptime VALUES(1,1798503343,1,200,115,'');
INSERT INTO uptime VALUES(1,1798503643,1,200,116,'');
INSERT INTO uptime VALUES(1,1798503943,1,200,117,'');
INSERT INTO uptime VALUES(1,1798504243,1,200,118,'');
INSERT INTO uptime VALUES(1,1798504543,1,200,119,'');
INSERT INTO uptime VALUES(1,1798504843,1,200,80,'');
INSERT INTO uptime VALUES(1,1798505143,1,200,81,'');
INSERT INTO uptime VALUES(1,1798505443,1,200,82,'');
INSERT INTO uptime VALUES(1,1798505743,1,200,83,'');
INSERT INTO uptime VALUES(1,1798506043,1,200,84,'');
INSERT INTO uptime VALUES(1,1798506343,1,200,85,'');
INSERT INTO uptime VALUES(1,1798506643,1,200,86,'');
INSERT INTO uptime VALUES(1,1798506943,1,200,87,'');
INSERT INTO uptime VALUES(1,1798507243,1,200,88,'');
INSERT INTO uptime VALUES(1,1798507543,1,200,89,'');
INSERT INTO uptime VALUES(1,1798507843,1,200,90,'');
INSERT INTO uptime VALUES(1,1798508143,1,200,91,'');
INSERT INTO uptime VALUES(1,1798508443,1,200,92,'');
INSERT INTO uptime VALUES(1,1798508743,1,200,93,'');
INSERT INTO uptime VALUES(1,1798509043,1,200,94,'');
INSERT INTO uptime VALUES(1,1798509343,1,200,95,'');
INSERT INTO uptime VALUES(1,1798509643,1,200,96,'');
INSERT INTO uptime VALUES(1,1798509943,1,200,97,'');
INSERT INTO uptime VALUES(1,1798510243,1,200,98,'');
INSERT INTO uptime VALUES(1,1798510543,1,200,99,'');
INSERT INTO uptime VALUES(1,1798510843,1,200,100,'');
INSERT INTO uptime VALUES(1,1798511143,1,200,101,'');
INSERT INTO uptime VALUES(1,1798511443,1,200,102,'');
INSERT INTO uptime VALUES(1,1798511743,1,200,103,'');
INSERT INTO uptime VALUES(1,1798512043,1,200,104,'');
INSERT INTO uptime VALUES(1,1798512343,1,200,105,'');
INSERT INTO uptime VALUES(1,1798512643,1,200,106,'');
INSERT INTO uptime VALUES(1,1798512943,1,200,107,'');
INSERT INTO uptime VALUES(1,1798513243,1,200,108,'');
INSERT INTO uptime VALUES(1,1798513543,1,200,109,'');
INSERT INTO uptime VALUES(1,1798513843,1,200,110,'');
INSERT INTO uptime VALUES(1,1798514143,1,200,111,'');
INSERT INTO uptime VALUES(1,1798514443,1,200,112,'');
INSERT INTO uptime VALUES(1,1798514743,1,200,113,'');
INSERT INTO uptime VALUES(1,1798515043,1,200,114,'');
INSERT INTO uptime VALUES(1,1798515343,1,200,115,'');
INSERT INTO uptime VALUES(1,1798515643,1,200,116,'');
INSERT INTO uptime VALUES(1,1798515943,1,200,117,'');
INSERT INTO uptime VALUES(1,1798516243,1,200,118,'');
INSERT INTO uptime VALUES(1,1798516543,1,200,119,'');
INSERT INTO uptime VALUES(1,1798516843,1,200,80,'');
INSERT INTO uptime VALUES(1,1798517143,1,200,81,'');
INSERT INTO uptime VALUES(1,1798517443,1,200,82,'');
INSERT INTO uptime VALUES(1,1798517743,1,200,83,'');
INSERT INTO uptime VALUES(1,1798518043,1,200,84,'');
INSERT INTO uptime VALUES(1,1798518343,1,200,85,'');
INSERT INTO uptime VALUES(1,1798518643,1,200,86,'');
INSERT INTO uptime VALUES(1,1798518943,1,200,87,'');
INSERT INTO uptime VALUES(1,1798519243,1,200,88,'');
INSERT INTO uptime VALUES(1,1798519543,1,200,89,'');
INSERT INTO uptime VALUES(1,1798519843,1,200,90,'');
INSERT INTO uptime VALUES(1,1798520143,1,200,91,'');
INSERT INTO uptime VALUES(1,1798520443,1,200,92,'');
INSERT INTO uptime VALUES(1,1798520743,1,200,93,'');
INSERT INTO uptime VALUES(1,1798521043,1,200,94,'');
INSERT INTO uptime VALUES(1,1798521343,1,200,95,'');
INSERT INTO uptime VALUES(1,1798521643,1,200,96,'');
INSERT INTO uptime VALUES(1,1798521943,1,200,97,'');
INSERT INTO uptime VALUES(1,1798522243,1,200,98,'');
INSERT INTO uptime VALUES(1,1798522543,1,200,99,'');
INSERT INTO uptime VALUES(1,1798522843,1,200,100,'');
INSERT INTO uptime VALUES(1,1798523143,1,200,101,'');
INSERT INTO uptime VALUES(1,1798523443,1,200,102,'');
INSERT INTO uptime VALUES(1,1798523743,1,200,103,'');
INSERT INTO uptime VALUES(1,1798524043,1,200,104,'');
INSERT INTO uptime VALUES(1,1798524343,1,200,105,'');
INSERT INTO uptime VALUES(1,1798524643,1,200,106,'');
INSERT INTO uptime VALUES(1,1798524943,1,200,107,'');
INSERT INTO uptime VALUES(1,1798525243,1,200,108,'');
INSERT INTO uptime VALUES(1,1798525543,1,200,109,'');
INSERT INTO uptime VALUES(1,1798525843,1,200,110,'');
INSERT INTO uptime VALUES(1,1798526143,1,200,111,'');
INSERT INTO uptime VALUES(1,1798526443,1,200,112,'');
INSERT INTO uptime VALUES(1,1798526743,1,200,113,'');
INSERT INTO uptime VALUES(1,1798527043,1,200,114,'');
INSERT INTO uptime VALUES(1,1798527343,1,200,115,'');
INSERT INTO uptime VALUES(1,1798527643,1,200,116,'');
INSERT INTO uptime VALUES(1,1798527943,1,200,117,'');
INSERT INTO uptime VALUES(1,1798528243,1,200,118,'');
INSERT INTO uptime VALUES(1,1798528543,1,200,119,'');
INSERT INTO uptime VALUES(1,1798528843,1,200,80,'');
INSERT INTO uptime VALUES(1,1798529143,1,200,81,'');
INSERT INTO uptime VALUES(1,1798529443,1,200,82,'');
INSERT INTO uptime VALUES(1,1798529743,1,200,83,'');
INSERT INTO uptime VALUES(1,1798530043,1,200,84,'');
INSERT INTO uptime VALUES(1,1798530343,1,200,85,'');
INSERT INTO uptime VALUES(1,1798530643,1,200,86,'');
INSERT INTO uptime VALUES(1,1798530943,1,200,87,'');
INSERT INTO uptime VALUES(1,1798531243,1,200,88,'');
INSERT INTO uptime VALUES(1,1798531543,1,200,89,'');
INSERT INTO uptime VALUES(1,1798531843,1,200,90,'');
INSERT INTO uptime VALUES(1,1798532143,1,200,91,'');
INSERT INTO uptime VALUES(1,1798532443,1,200,92,'');
INSERT INTO uptime VALUES(1,1798532743,1,200,93,'');
INSERT INTO uptime VALUES(1,1798533043,1,200,94,'');
INSERT INTO uptime VALUES(1,1798533343,1,200,95,'');
INSERT INTO uptime VALUES(3,1798360843,1,200,80,'');
INSERT INTO uptime VALUES(3,1798361743,1,200,83,'');
INSERT INTO uptime VALUES(3,1798362643,1,200,86,'');
INSERT INTO uptime VALUES(3,1798363543,1,200,89,'');
INSERT INTO uptime VALUES(3,1798364443,1,200,92,'');
INSERT INTO uptime VALUES(3,1798365343,1,200,95,'');
INSERT INTO uptime VALUES(3,1798366243,1,200,98,'');
INSERT INTO uptime VALUES(3,1798367143,1,200,101,'');
INSERT INTO uptime VALUES(3,1798368043,1,200,104,'');
INSERT INTO uptime VALUES(3,1798368943,1,200,107,'');
INSERT INTO uptime VALUES(3,1798369843,1,200,110,'');
INSERT INTO uptime VALUES(3,1798370743,1,200,113,'');
INSERT INTO uptime VALUES(3,1798371643,1,200,116,'');
INSERT INTO uptime VALUES(3,1798372543,1,200,119,'');
INSERT INTO uptime VALUES(3,1798373443,1,200,82,'');
INSERT INTO uptime VALUES(3,1798374343,1,200,85,'');
INSERT INTO uptime VALUES(3,1798375243,1,200,88,'');
INSERT INTO uptime VALUES(3,1798376143,1,200,91,'');
INSERT INTO uptime VALUES(3,1798377043,1,200,94,'');
INSERT INTO uptime VALUES(3,1798377943,1,200,97,'');
INSERT INTO uptime VALUES(3,1798378843,1,200,100,'');
INSERT INTO uptime VALUES(3,1798379743,1,200,103,'');
INSERT INTO uptime VALUES(3,1798380643,1,200,106,'');
INSERT INTO uptime VALUES(3,1798381543,1,200,109,'');
INSERT INTO uptime VALUES(3,1798382443,1,200,112,'');
INSERT INTO uptime VALUES(3,1798383343,1,200,115,'');
INSERT INTO uptime VALUES(3,1798384243,1,200,118,'');
INSERT INTO uptime VALUES(3,1798385143,1,200,81,'');
INSERT INTO uptime VALUES(3,1798386043,1,200,84,'');
INSERT INTO uptime VALUES(3,1798386943,1,200,87,'');
INSERT INTO uptime VALUES(3,1798387843,1,200,90,'');
INSERT INTO uptime VALUES(3,1798388743,1,200,93,'');
INSERT INTO uptime VALUES(3,1798389643,1,200,96,'');
INSERT INTO uptime VALUES(3,1798390543,1,200,99,'');
INSERT INTO uptime VALUES(3,1798391443,1,200,102,'');
INSERT INTO uptime VALUES(3,1798392343,1,200,105,'');
INSERT INTO uptime VALUES(3,1798393243,1,200,108,'');
INSERT INTO uptime VALUES(3,1798394143,1,200,111,'');
INSERT INTO uptime VALUES(3,1798395043,1,200,114,'');
INSERT INTO uptime VALUES(3,1798395943,1,200,117,'');
INSERT INTO uptime VALUES(3,1798396843,1,200,80,'');
INSERT INTO uptime VALUES(3,1798397743,1,200,83,'');
INSERT INTO uptime VALUES(3,1798398643,1,200,86,'');
INSERT INTO uptime VALUES(3,1798399543,1,200,89,'');
INSERT INTO uptime VALUES(3,1798400443,1,200,92,'');
INSERT INTO uptime VALUES(3,1798401343,1,200,95,'');
INSERT INTO uptime VALUES(3,1798402243,1,200,98,'');
INSERT INTO uptime VALUES(3,1798403143,1,200,101,'');
INSERT INTO uptime VALUES(3,1798404043,1,200,104,'');
INSERT INTO uptime VALUES(3,1798404943,1,200,107,'');
INSERT INTO uptime VALUES(3,1798405843,1,200,110,'');
INSERT INTO uptime VALUES(3,1798406743,1,200,113,'');
INSERT INTO uptime VALUES(3,1798407643,1,200,116,'');
INSERT INTO uptime VALUES(3,1798408543,1,200,119,'');
INSERT INTO uptime VALUES(3,1798409443,1,200,82,'');
INSERT INTO uptime VALUES(3,1798410343,1,200,85,'');
INSERT INTO uptime VALUES(3,1798411243,1,200,88,'');
INSERT INTO uptime VALUES(3,1798412143,1,200,91,'');
INSERT INTO uptime VALUES(3,1798413043,1,200,94,'');
INSERT INTO uptime VALUES(3,1798413943,1,200,97,'');
INSERT INTO uptime VALUES(3,1798414843,1,200,100,'');
INSERT INTO uptime VALUES(3,1798415743,1,200,103,'');
INSERT INTO uptime VALUES(3,1798416643,1,200,106,'');
INSERT INTO uptime VALUES(3,1798417543,1,200,109,'');
INSERT INTO uptime VALUES(3,1798418443,1,200,112,'');
INSERT INTO uptime VALUES(3,1798419343,1,200,115,'');
INSERT INTO uptime VALUES(3,1798420243,1,200,118,'');
INSERT INTO uptime VALUES(3,1798421143,1,200,81,'');
INSERT INTO uptime VALUES(3,1798422043,1,200,84,'');
INSERT INTO uptime VALUES(3,1798422943,1,200,87,'');
INSERT INTO uptime VALUES(3,1798423843,1,200,90,'');
INSERT INTO uptime VALUES(3,1798424743,1,200,93,'');
INSERT INTO uptime VALUES(3,1798425643,1,200,96,'');
INSERT INTO uptime VALUES(3,1798426543,1,200,99,'');
INSERT INTO uptime VALUES(3,1798427443,1,200,102,'');
INSERT INTO uptime VALUES(3,1798428343,1,200,105,'');
INSERT INTO uptime VALUES(3,1798429243,1,200,108,'');
INSERT INTO uptime VALUES(3,1798430143,1,200,111,'');
INSERT INTO uptime VALUES(3,1798431043,1,200,114,'');
INSERT INTO uptime VALUES(3,1798431943,1,200,117,'');
INSERT INTO uptime VALUES(3,1798432843,1,200,80,'');
INSERT INTO uptime VALUES(3,1798433743,1,200,83,'');
INSERT INTO uptime VALUES(3,1798434643,1,200,86,'');
INSERT INTO uptime VALUES(3,1798435543,1,200,89,'');
INSERT INTO uptime VALUES(3,1798436443,1,200,92,'');
INSERT INTO uptime VALUES(3,1798437343,1,200,95,'');
INSERT INTO uptime VALUES(3,1798438243,1,200,98,'');
INSERT INTO uptime VALUES(3,1798439143,1,200,101,'');
INSERT INTO uptime VALUES(3,1798440043,1,200,104,'');
INSERT INTO uptime VALUES(3,1798440943,1,200,107,'');
INSERT INTO uptime VALUES(3,1798441843,1,200,110,'');
INSERT INTO uptime VALUES(3,1798442743,1,200,113,'');
INSERT INTO uptime VALUES(3,1798443643,1,200,116,'');
INSERT INTO uptime VALUES(3,1798444543,1,200,119,'');
INSERT INTO uptime VALUES(3,1798445443,1,200,82,'');
INSERT INTO uptime VALUES(3,1798446343,1,200,85,'');
INSERT INTO uptime VALUES(3,1798447243,1,200,88,'');
INSERT INTO uptime VALUES(3,1798448143,1,200,91,'');
INSERT INTO uptime VALUES(3,1798449043,1,200,94,'');
INSERT INTO uptime VALUES(3,1798449943,1,200,97,'');
INSERT INTO uptime VALUES(3,1798450843,1,200,100,'');
INSERT INTO uptime VALUES(3,1798451743,1,200,103,'');
INSERT INTO uptime VALUES(3,1798452643,1,200,106,'');
INSERT INTO uptime VALUES(3,1798453543,1,200,109,'');
INSERT INTO uptime VALUES(3,1798454443,1,200,112,'');
INSERT INTO uptime VALUES(3,1798455343,1,200,115,'');
INSERT INTO uptime VALUES(3,1798456243,1,200,118,'');
INSERT INTO uptime VALUES(3,1798457143,1,200,81,'');
INSERT INTO uptime VALUES(3,1798458043,1,200,84,'');
INSERT INTO uptime VALUES(3,1798458943,1,200,87,'');
INSERT INTO uptime VALUES(3,1798459843,1,200,90,'');
INSERT INTO uptime VALUES(3,1798460743,1,200,93,'');
INSERT INTO uptime VALUES(3,1798461643,1,200,96,'');
INSERT INTO uptime VALUES(3,1798462543,1,200,99,'');
INSERT INTO uptime VALUES(3,1798463443,1,200,102,'');
INSERT INTO uptime VALUES(3,1798464343,1,200,105,'');
INSERT INTO uptime VALUES(3,1798465243,1,200,108,'');
INSERT INTO uptime VALUES(3,1798466143,1,200,111,'');
INSERT INTO uptime VALUES(3,1798467043,1,200,114,'');
INSERT INTO uptime VALUES(3,1798467943,1,200,117,'');
INSERT INTO uptime VALUES(3,1798468843,1,200,80,'');
INSERT INTO uptime VALUES(3,1798469743,1,200,83,'');
INSERT INTO uptime VALUES(3,1798470643,1,200,86,'');
INSERT INTO uptime VALUES(3,1798471543,1,200,89,'');
INSERT INTO uptime VALUES(3,1798472443,1,200,92,'');
INSERT INTO uptime VALUES(3,1798473343,1,200,95,'');
INSERT INTO uptime VALUES(3,1798474243,1,200,98,'');
INSERT INTO uptime VALUES(3,1798475143,1,200,101,'');
INSERT INTO uptime VALUES(3,1798476043,1,200,104,'');
INSERT INTO uptime VALUES(3,1798476943,1,200,107,'');
INSERT INTO uptime VALUES(3,1798477843,1,200,110,'');
INSERT INTO uptime VALUES(3,1798478743,1,200,113,'');
INSERT INTO uptime VALUES(3,1798479643,1,200,116,'');
INSERT INTO uptime VALUES(3,1798480543,1,200,119,'');
INSERT INTO uptime VALUES(3,1798481443,1,200,82,'');
INSERT INTO uptime VALUES(3,1798482343,1,200,85,'');
INSERT INTO uptime VALUES(3,1798483243,1,200,88,'');
INSERT INTO uptime VALUES(3,1798484143,1,200,91,'');
INSERT INTO uptime VALUES(3,1798485043,1,200,94,'');
INSERT INTO uptime VALUES(3,1798485943,1,200,97,'');
INSERT INTO uptime VALUES(3,1798486843,1,200,100,'');
INSERT INTO uptime VALUES(3,1798487743,1,200,103,'');
INSERT INTO uptime VALUES(3,1798488643,1,200,106,'');
INSERT INTO uptime VALUES(3,1798489543,1,200,109,'');
INSERT INTO uptime VALUES(3,1798490443,1,200,112,'');
INSERT INTO uptime VALUES(3,1798491343,1,200,115,'');
INSERT INTO uptime VALUES(3,1798492243,1,200,118,'');
INSERT INTO uptime VALUES(3,1798493143,1,200,81,'');
INSERT INTO uptime VALUES(3,1798494043,1,200,84,'');
INSERT INTO uptime VALUES(3,1798494943,1,200,87,'');
INSERT INTO uptime VALUES(3,1798495843,1,200,90,'');
INSERT INTO uptime VALUES(3,1798496743,1,200,93,'');
INSERT INTO uptime VALUES(3,1798497643,1,200,96,'');
INSERT INTO uptime VALUES(3,1798498543,1,200,99,'');
INSERT INTO uptime VALUES(3,1798499443,1,200,102,'');
INSERT INTO uptime VALUES(3,1798500343,1,200,105,'');
INSERT INTO uptime VALUES(3,1798501243,1,200,108,'');
INSERT INTO uptime VALUES(3,1798502143,1,200,111,'');
INSERT INTO uptime VALUES(3,1798503043,1,200,114,'');
INSERT INTO uptime VALUES(3,1798503943,1,200,117,'');
INSERT INTO uptime VALUES(3,1798504843,1,200,80,'');
INSERT INTO uptime VALUES(3,1798505743,1,200,83,'');
INSERT INTO uptime VALUES(3,1798506643,1,200,86,'');
INSERT INTO uptime VALUES(3,1798507543,1,200,89,'');
INSERT INTO uptime VALUES(3,1798508443,1,200,92,'');
INSERT INTO uptime VALUES(3,1798509343,1,200,95,'');
INSERT INTO uptime VALUES(3,1798510243,1,200,98,'');
INSERT INTO uptime VALUES(3,1798511143,1,200,101,'');
INSERT INTO uptime VALUES(3,1798512043,1,200,104,'');
INSERT INTO uptime VALUES(3,1798512943,1,200,107,'');
INSERT INTO uptime VALUES(3,1798513843,1,200,110,'');
INSERT INTO uptime VALUES(3,1798514743,1,200,113,'');
INSERT INTO uptime VALUES(3,1798515643,1,200,116,'');
INSERT INTO uptime VALUES(3,1798516543,1,200,119,'');
INSERT INTO uptime VALUES(3,1798517443,1,200,82,'');
INSERT INTO uptime VALUES(3,1798518343,1,200,85,'');
INSERT INTO uptime VALUES(3,1798519243,1,200,88,'');
INSERT INTO uptime VALUES(3,1798520143,1,200,91,'');
INSERT INTO uptime VALUES(3,1798521043,1,200,94,'');
INSERT INTO uptime VALUES(3,1798521943,1,200,97,'');
INSERT INTO uptime VALUES(3,1798522843,1,200,100,'');
INSERT INTO uptime VALUES(3,1798523743,1,200,103,'');
INSERT INTO uptime VALUES(3,1798524643,1,200,106,'');
INSERT INTO uptime VALUES(3,1798525543,1,200,109,'');
INSERT INTO uptime VALUES(3,1798526443,1,200,112,'');
INSERT INTO uptime VALUES(3,1798527343,1,200,115,'');
INSERT INTO uptime VALUES(3,1798528243,1,200,118,'');
INSERT INTO uptime VALUES(3,1798529143,1,200,81,'');
INSERT INTO uptime VALUES(3,1798530043,1,200,84,'');
INSERT INTO uptime VALUES(3,1798530943,1,200,87,'');
INSERT INTO uptime VALUES(3,1798531843,1,200,90,'');
INSERT INTO uptime VALUES(3,1798532743,1,200,93,'');
INSERT INTO uptime VALUES(4,1798360843,1,200,80,'');
INSERT INTO uptime VALUES(4,1798361743,1,200,83,'');
INSERT INTO uptime VALUES(4,1798362643,1,200,86,'');
INSERT INTO uptime VALUES(4,1798363543,1,200,89,'');
INSERT INTO uptime VALUES(4,1798364443,1,200,92,'');
INSERT INTO uptime VALUES(4,1798365343,1,200,95,'');
INSERT INTO uptime VALUES(4,1798366243,1,200,98,'');
INSERT INTO uptime VALUES(4,1798367143,1,200,101,'');
INSERT INTO uptime VALUES(4,1798368043,1,200,104,'');
INSERT INTO uptime VALUES(4,1798368943,1,200,107,'');
INSERT INTO uptime VALUES(4,1798369843,1,200,110,'');
INSERT INTO uptime VALUES(4,1798370743,1,200,113,'');
INSERT INTO uptime VALUES(4,1798371643,1,200,116,'');
INSERT INTO uptime VALUES(4,1798372543,1,200,119,'');
INSERT INTO uptime VALUES(4,1798373443,1,200,82,'');
INSERT INTO uptime VALUES(4,1798374343,1,200,85,'');
INSERT INTO uptime VALUES(4,1798375243,1,200,88,'');
INSERT INTO uptime VALUES(4,1798376143,1,200,91,'');
INSERT INTO uptime VALUES(4,1798377043,1,200,94,'');
INSERT INTO uptime VALUES(4,1798377943,1,200,97,'');
INSERT INTO uptime VALUES(4,1798378843,1,200,100,'');
INSERT INTO uptime VALUES(4,1798379743,1,200,103,'');
INSERT INTO uptime VALUES(4,1798380643,1,200,106,'');
INSERT INTO uptime VALUES(4,1798381543,1,200,109,'');
INSERT INTO uptime VALUES(4,1798382443,1,200,112,'');
INSERT INTO uptime VALUES(4,1798383343,1,200,115,'');
INSERT INTO uptime VALUES(4,1798384243,1,200,118,'');
INSERT INTO uptime VALUES(4,1798385143,1,200,81,'');
INSERT INTO uptime VALUES(4,1798386043,1,200,84,'');
INSERT INTO uptime VALUES(4,1798386943,1,200,87,'');
INSERT INTO uptime VALUES(4,1798387843,1,200,90,'');
INSERT INTO uptime VALUES(4,1798388743,1,200,93,'');
INSERT INTO uptime VALUES(4,1798389643,1,200,96,'');
INSERT INTO uptime VALUES(4,1798390543,1,200,99,'');
INSERT INTO uptime VALUES(4,1798391443,1,200,102,'');
INSERT INTO uptime VALUES(4,1798392343,1,200,105,'');
INSERT INTO uptime VALUES(4,1798393243,1,200,108,'');
INSERT INTO uptime VALUES(4,1798394143,1,200,111,'');
INSERT INTO uptime VALUES(4,1798395043,1,200,114,'');
INSERT INTO uptime VALUES(4,1798395943,1,200,117,'');
INSERT INTO uptime VALUES(4,1798396843,1,200,80,'');
INSERT INTO uptime VALUES(4,1798397743,1,200,83,'');
INSERT INTO uptime VALUES(4,1798398643,1,200,86,'');
INSERT INTO uptime VALUES(4,1798399543,1,200,89,'');
INSERT INTO uptime VALUES(4,1798400443,1,200,92,'');
INSERT INTO uptime VALUES(4,1798401343,1,200,95,'');
INSERT INTO uptime VALUES(4,1798402243,1,200,98,'');
INSERT INTO uptime VALUES(4,1798403143,1,200,101,'');
INSERT INTO uptime VALUES(4,1798404043,1,200,104,'');
INSERT INTO uptime VALUES(4,1798404943,1,200,107,'');
INSERT INTO uptime VALUES(4,1798405843,1,200,110,'');
INSERT INTO uptime VALUES(4,1798406743,1,200,113,'');
INSERT INTO uptime VALUES(4,1798407643,1,200,116,'');
INSERT INTO uptime VALUES(4,1798408543,1,200,119,'');
INSERT INTO uptime VALUES(4,1798409443,1,200,82,'');
INSERT INTO uptime VALUES(4,1798410343,1,200,85,'');
INSERT INTO uptime VALUES(4,1798411243,1,200,88,'');
INSERT INTO uptime VALUES(4,1798412143,1,200,91,'');
INSERT INTO uptime VALUES(4,1798413043,1,200,94,'');
INSERT INTO uptime VALUES(4,1798413943,1,200,97,'');
INSERT INTO uptime VALUES(4,1798414843,1,200,100,'');
INSERT INTO uptime VALUES(4,1798415743,1,200,103,'');
INSERT INTO uptime VALUES(4,1798416643,1,200,106,'');
INSERT INTO uptime VALUES(4,1798417543,1,200,109,'');
INSERT INTO uptime VALUES(4,1798418443,1,200,112,'');
INSERT INTO uptime VALUES(4,1798419343,1,200,115,'');
INSERT INTO uptime VALUES(4,1798420243,1,200,118,'');
INSERT INTO uptime VALUES(4,1798421143,1,200,81,'');
INSERT INTO uptime VALUES(4,1798422043,1,200,84,'');
INSERT INTO uptime VALUES(4,1798422943,1,200,87,'');
INSERT INTO uptime VALUES(4,1798423843,1,200,90,'');
INSERT INTO uptime VALUES(4,1798424743,1,200,93,'');
INSERT INTO uptime VALUES(4,1798425643,1,200,96,'');
INSERT INTO uptime VALUES(4,1798426543,1,200,99,'');
INSERT INTO uptime VALUES(4,1798427443,1,200,102,'');
INSERT INTO uptime VALUES(4,1798428343,1,200,105,'');
INSERT INTO uptime VALUES(4,1798429243,1,200,108,'');
INSERT INTO uptime VALUES(4,1798430143,1,200,111,'');
INSERT INTO uptime VALUES(4,1798431043,1,200,114,'');
INSERT INTO uptime VALUES(4,1798431943,1,200,117,'');
INSERT INTO uptime VALUES(4,1798432843,1,200,80,'');
INSERT INTO uptime VALUES(4,1798433743,1,200,83,'');
INSERT INTO uptime VALUES(4,1798434643,1,200,86,'');
INSERT INTO uptime VALUES(4,1798435543,1,200,89,'');
INSERT INTO uptime VALUES(4,1798436443,1,200,92,'');
INSERT INTO uptime VALUES(4,1798437343,1,200,95,'');
INSERT INTO uptime VALUES(4,1798438243,1,200,98,'');
INSERT INTO uptime VALUES(4,1798439143,1,200,101,'');
INSERT INTO uptime VALUES(4,1798440043,1,200,104,'');
INSERT INTO uptime VALUES(4,1798440943,1,200,107,'');
INSERT INTO uptime VALUES(4,1798441843,1,200,110,'');
INSERT INTO uptime VALUES(4,1798442743,1,200,113,'');
INSERT INTO uptime VALUES(4,1798443643,1,200,116,'');
INSERT INTO uptime VALUES(4,1798444543,1,200,119,'');
INSERT INTO uptime VALUES(4,1798445443,1,200,82,'');
INSERT INTO uptime VALUES(4,1798446343,1,200,85,'');
INSERT INTO uptime VALUES(4,1798447243,1,200,88,'');
INSERT INTO uptime VALUES(4,1798448143,1,200,91,'');
INSERT INTO uptime VALUES(4,1798449043,1,200,94,'');
INSERT INTO uptime VALUES(4,1798449943,1,200,97,'');
INSERT INTO uptime VALUES(4,1798450843,1,200,100,'');
INSERT INTO uptime VALUES(4,1798451743,1,200,103,'');
INSERT INTO uptime VALUES(4,1798452643,1,200,106,'');
INSERT INTO uptime VALUES(4,1798453543,1,200,109,'');
INSERT INTO uptime VALUES(4,1798454443,1,200,112,'');
INSERT INTO uptime VALUES(4,1798455343,1,200,115,'');
INSERT INTO uptime VALUES(4,1798456243,1,200,118,'');
INSERT INTO uptime VALUES(4,1798457143,1,200,81,'');
INSERT INTO uptime VALUES(4,1798458043,1,200,84,'');
INSERT INTO uptime VALUES(4,1798458943,1,200,87,'');
INSERT INTO uptime VALUES(4,1798459843,1,200,90,'');
INSERT INTO uptime VALUES(4,1798460743,1,200,93,'');
INSERT INTO uptime VALUES(4,1798461643,1,200,96,'');
INSERT INTO uptime VALUES(4,1798462543,1,200,99,'');
INSERT INTO uptime VALUES(4,1798463443,1,200,102,'');
INSERT INTO uptime VALUES(4,1798464343,1,200,105,'');
INSERT INTO uptime VALUES(4,1798465243,1,200,108,'');
INSERT INTO uptime VALUES(4,1798466143,1,200,111,'');
INSERT INTO uptime VALUES(4,1798467043,1,200,114,'');
INSERT INTO uptime VALUES(4,1798467943,1,200,117,'');
INSERT INTO uptime VALUES(4,1798468843,1,200,80,'');
INSERT INTO uptime VALUES(4,1798469743,1,200,83,'');
INSERT INTO uptime VALUES(4,1798470643,1,200,86,'');
INSERT INTO uptime VALUES(4,1798471543,1,200,89,'');
INSERT INTO uptime VALUES(4,1798472443,1,200,92,'');
INSERT INTO uptime VALUES(4,1798473343,1,200,95,'');
INSERT INTO uptime VALUES(4,1798474243,1,200,98,'');
INSERT INTO uptime VALUES(4,1798475143,1,200,101,'');
INSERT INTO uptime VALUES(4,1798476043,1,200,104,'');
INSERT INTO uptime VALUES(4,1798476943,1,200,107,'');
INSERT INTO uptime VALUES(4,1798477843,1,200,110,'');
INSERT INTO uptime VALUES(4,1798478743,1,200,113,'');
INSERT INTO uptime VALUES(4,1798479643,1,200,116,'');
INSERT INTO uptime VALUES(4,1798480543,1,200,119,'');
INSERT INTO uptime VALUES(4,1798481443,1,200,82,'');
INSERT INTO uptime VALUES(4,1798482343,1,200,85,'');
INSERT INTO uptime VALUES(4,1798483243,1,200,88,'');
INSERT INTO uptime VALUES(4,1798484143,1,200,91,'');
INSERT INTO uptime VALUES(4,1798485043,1,200,94,'');
INSERT INTO uptime VALUES(4,1798485943,1,200,97,'');
INSERT INTO uptime VALUES(4,1798486843,1,200,100,'');
INSERT INTO uptime VALUES(4,1798487743,1,200,103,'');
INSERT INTO uptime VALUES(4,1798488643,1,200,106,'');
INSERT INTO uptime VALUES(4,1798489543,1,200,109,'');
INSERT INTO uptime VALUES(4,1798490443,1,200,112,'');
INSERT INTO uptime VALUES(4,1798491343,1,200,115,'');
INSERT INTO uptime VALUES(4,1798492243,1,200,118,'');
INSERT INTO uptime VALUES(4,1798493143,1,200,81,'');
INSERT INTO uptime VALUES(4,1798494043,1,200,84,'');
INSERT INTO uptime VALUES(4,1798494943,1,200,87,'');
INSERT INTO uptime VALUES(4,1798495843,1,200,90,'');
INSERT INTO uptime VALUES(4,1798496743,1,200,93,'');
INSERT INTO uptime VALUES(4,1798497643,1,200,96,'');
INSERT INTO uptime VALUES(4,1798498543,1,200,99,'');
INSERT INTO uptime VALUES(4,1798499443,1,200,102,'');
INSERT INTO uptime VALUES(4,1798500343,1,200,105,'');
INSERT INTO uptime VALUES(4,1798501243,1,200,108,'');
INSERT INTO uptime VALUES(4,1798502143,1,200,111,'');
INSERT INTO uptime VALUES(4,1798503043,1,200,114,'');
INSERT INTO uptime VALUES(4,1798503943,1,200,117,'');
INSERT INTO uptime VALUES(4,1798504843,1,200,80,'');
INSERT INTO uptime VALUES(4,1798505743,1,200,83,'');
INSERT INTO uptime VALUES(4,1798506643,1,200,86,'');
INSERT INTO uptime VALUES(4,1798507543,1,200,89,'');
INSERT INTO uptime VALUES(4,1798508443,1,200,92,'');
INSERT INTO uptime VALUES(4,1798509343,1,200,95,'');
INSERT INTO uptime VALUES(4,1798510243,1,200,98,'');
INSERT INTO uptime VALUES(4,1798511143,1,200,101,'');
INSERT INTO uptime VALUES(4,1798512043,1,200,104,'');
INSERT INTO uptime VALUES(4,1798512943,1,200,107,'');
INSERT INTO uptime VALUES(4,1798513843,1,200,110,'');
INSERT INTO uptime VALUES(4,1798514743,1,200,113,'');
INSERT INTO uptime VALUES(4,1798515643,1,200,116,'');
INSERT INTO uptime VALUES(4,1798516543,1,200,119,'');
INSERT INTO uptime VALUES(4,1798517443,1,200,82,'');
INSERT INTO uptime VALUES(4,1798518343,1,200,85,'');
INSERT INTO uptime VALUES(4,1798519243,1,200,88,'');
INSERT INTO uptime VALUES(4,1798520143,1,200,91,'');
INSERT INTO uptime VALUES(4,1798521043,1,200,94,'');
INSERT INTO uptime VALUES(4,1798521943,1,200,97,'');
INSERT INTO uptime VALUES(4,1798522843,1,200,100,'');
INSERT INTO uptime VALUES(4,1798523743,1,200,103,'');
INSERT INTO uptime VALUES(4,1798524643,1,200,106,'');
INSERT INTO uptime VALUES(4,1798525543,1,200,109,'');
INSERT INTO uptime VALUES(4,1798526443,1,200,112,'');
INSERT INTO uptime VALUES(4,1798527343,1,200,115,'');
INSERT INTO uptime VALUES(4,1798528243,1,200,118,'');
INSERT INTO uptime VALUES(4,1798529143,0,503,81,'The home page answered 503.');
INSERT INTO uptime VALUES(4,1798530043,0,503,84,'The home page answered 503.');
INSERT INTO uptime VALUES(4,1798530943,0,503,87,'The home page answered 503.');
INSERT INTO uptime VALUES(4,1798531843,0,503,90,'The home page answered 503.');
INSERT INTO uptime VALUES(4,1798532743,0,503,93,'The home page answered 503.');
CREATE TABLE monitors (
    site_id        INTEGER PRIMARY KEY REFERENCES sites (id) ON DELETE CASCADE,
    cert_expires   INTEGER,
    domain         TEXT,
    domain_expires INTEGER,
    domain_note    TEXT NOT NULL DEFAULT '',
    domain_at      INTEGER,
    pagespeed      TEXT,
    pagespeed_at   INTEGER
) STRICT;
INSERT INTO monitors VALUES(1,1799311243,'corner-bakery.example',1815813643,'',1798533634,'{"at":1798533643,"cls":"0.01","lcp":"1.9 s","score":91,"tbt":"40 ms"}',1798533643);
INSERT INTO monitors VALUES(2,NULL,NULL,NULL,'A local address: there''s no domain to renew and PageSpeed can''t reach it.',1798533636,NULL,NULL);
INSERT INTO monitors VALUES(3,NULL,NULL,NULL,'A local address: there''s no domain to renew and PageSpeed can''t reach it.',1798533638,NULL,NULL);
INSERT INTO monitors VALUES(4,NULL,NULL,NULL,'A local address: there''s no domain to renew and PageSpeed can''t reach it.',1798533639,NULL,NULL);
CREATE TABLE clients (
    id       INTEGER PRIMARY KEY,
    name     TEXT NOT NULL UNIQUE COLLATE NOCASE,
    email    TEXT NOT NULL DEFAULT '',
    notes    TEXT NOT NULL DEFAULT '',
    added_at INTEGER NOT NULL DEFAULT (unixepoch())
) STRICT;
INSERT INTO clients VALUES(1,'Corner Bakery Ltd','ana@example.com','Pays yearly.',1798533632);
INSERT INTO clients VALUES(2,'Bo''s Bikes','','Pays yearly.',1798533632);
CREATE TABLE costs (
    id        INTEGER PRIMARY KEY,
    site_id   INTEGER REFERENCES sites (id) ON DELETE CASCADE,
    client_id INTEGER REFERENCES clients (id) ON DELETE CASCADE,
    kind      TEXT NOT NULL CHECK (kind IN ('cost', 'charge')),
    label     TEXT NOT NULL,
    cents     INTEGER NOT NULL CHECK (cents >= 0),
    currency  TEXT NOT NULL,
    every     TEXT NOT NULL CHECK (every IN ('month', 'year', 'once')),
    -- "2027-03-01", when it renews or is due.
    renews_on TEXT,
    CHECK ((site_id IS NULL) != (client_id IS NULL))
) STRICT;
INSERT INTO costs VALUES(1,1,NULL,'cost','Hosting',1250,'EUR','month',NULL);
INSERT INTO costs VALUES(2,3,NULL,'cost','Domain',1250,'EUR','year','2027-03-01');
INSERT INTO costs VALUES(3,NULL,1,'charge','Care plan',1250,'EUR','month',NULL);
INSERT INTO costs VALUES(4,NULL,2,'charge','New site',1250,'EUR','once',NULL);
CREATE TABLE bundles (
    id      INTEGER PRIMARY KEY,
    name    TEXT NOT NULL UNIQUE COLLATE NOCASE,
    plugins TEXT NOT NULL DEFAULT '[]'
) STRICT;
INSERT INTO bundles VALUES(1,'Every site','["classic-editor"]');
CREATE TABLE settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
) STRICT;
INSERT INTO settings VALUES('app','{"report_name":"Studio North","report_footer":"hello@example.com","report_accent":"#1f6feb","white_label":true,"search_console":false,"agentedseo":true,"auto_update":true}');
CREATE INDEX uptime_by_site ON uptime (site_id, at);
COMMIT;
PRAGMA user_version = 11;
