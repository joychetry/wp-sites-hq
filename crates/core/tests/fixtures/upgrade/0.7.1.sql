-- SPDX-License-Identifier: GPL-3.0-or-later
-- A data folder WP Sites HQ 0.7.1 filled itself; see README.md. Every name, address and token in it is made up.
PRAGMA foreign_keys=OFF;
BEGIN TRANSACTION;
CREATE TABLE credentials (
    name       TEXT PRIMARY KEY NOT NULL,
    blob       BLOB NOT NULL,
    updated_at INTEGER NOT NULL DEFAULT (unixepoch())
) STRICT;
INSERT INTO credentials VALUES('site:1',x'ac35bb2b6534671a641f35fd9d167a2a77e1cfb5f397915245472f927602db4a99db28f0c3e734ead4a893874097a252fa7e384e6bb76ca8114cd377255f3606dce167f7ca29f66230c0fe7b28c22a6f82077709d6365d14ef37bfc0352e256736c8f03a0150d36c7852c54470ec8f008976652c33866c326ea01ad145bf0e2bdc9f6223db6894',1798533626);
INSERT INTO credentials VALUES('site:2',x'e7eb9ea9552a4aa7c85bde2a80166f98fac82ad576af5bdef9e495a56303e3995437d11812b47c7fab88550b4ff6a4de3489efbe4eadc536fd70646c1747c8cec4b11171764336a86f42985aa0f5a4628cccdd0296ac9470c5d63b892c85557255bb2ed3571923d9863c94f4cdb0760456e81f661c3878632f7b4e37931157175bb78ccbd74897',1798533626);
INSERT INTO credentials VALUES('site:2:folder',x'38aeaef703aa5d6712a8d6892f0e970b3d85590770357ada9a6a6eb5d9f569b278544bb5d677033c2d67fa93addacdbdde6395eab8b8ff7c6f2c6964ab495b58380365ad22703dfd46d7dd457348bed303d18be2dda1d34f5ee7',1798533615);
INSERT INTO credentials VALUES('site:3',x'c34c9edb8f9c62e04aaed96d13e03b2d41ac4d79045d7b87311f45e7e39581b5e5c034578a96b8f913d4e809f82e8e6e73261d222ee56e142c1ecbac6f66a37ff7198048b6e760439e1c955510489daa328de57c9764488bb2f45592644468a2aa8dbc51574092',1798533615);
INSERT INTO credentials VALUES('site:4',x'f4efa5aa949aca6053478971535e3d50752d3c3dc789faf65831a9385c2102c5e5778fc9edbd5a728f579d321da7d9cb5705b37d1c7bb9f738f9d57de9cc292dbd8603226625faad5618fe3273a11c06e1603d6e55a7ae47a1d95271bfb8dc881ec5f2f0a7d800f66d1685b1794e521945758bb08f2ba9f5390f39c25df5d6e47befc055c7a31f',1798533626);
INSERT INTO credentials VALUES('site:1:agent',x'3d7dafbee32bdb3e91940fe23dbcee007c4d4ae4dd4378f915d4cf9d308947ff20676f5ec9222f9b2b108ea99e7d7b4103263b1d82742822fa5ae6321a43842aef1bdc818368f8a00c5bc4cdd77d420bf975fe95fab04b87be51e88227753cbf43aa71804395b4841304de61fc1a464b39ac51df9d008cd4c2afde68a52414b2df0365aa2d3929d0fc243f94567ee835916611',1798533626);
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
INSERT INTO sites VALUES(1,'http://127.0.0.1:10001','Test Site','classic_monks','http://127.0.0.1:10001/wp-json/classic-monks/v1/mcp','{"issuer":"http://127.0.0.1:10001","token_endpoint":"http://127.0.0.1:10001/wp-json/classic-monks/v1/oauth/token","revocation_endpoint":"http://127.0.0.1:10001/wp-json/classic-monks/v1/oauth/revoke","client_id":"cmc_test_1"}',NULL,'7.1.3','8.4.26','2.6.0-dev','{"abilities":["get-posts","update-post","get-site-snapshot","list-plugin-versions","update-plugin","rollback-plugin","activate-plugin","deactivate-plugin","uninstall-plugin","set-plugin-auto-update","install-plugin","install-zip","get-http-status","get-error-log-since","verify-core-checksums","verify-plugin-checksums","list-post-types","get-post-by-id","get-terms","get-media","create-post","delete-post","import-media-from-url","get-post-meta","list-revisions","restore-revision","untrash-post","upload-media","update-media","replace-media","restore-replaced-media","trash-media","restore-media","get-acf-fields","update-acf-fields","get-users","create-user","update-user","delete-user","send-password-reset","get-comments","moderate-comment","reply-to-comment","create-login-link","get-features","update-features","get-settings-schema","get-settings","update-settings","list-ai-activity","undo-operation","list-pending-approvals","get-404-report","get-search-report","get-unused-media-report","get-login-security-report","get-2fa-report","list-products","get-store-overview","update-products","get-hq-status"],"approvals":true,"connector":{"hosts":[{"connector":"1.1.0","name":"Classic Monks Pro","version":"2.6.0-dev"},{"connector":"1.1.0","name":"WP Sites HQ","version":"1.0.0"}],"version":"1.1.0"},"degraded":false,"environment":"local","hq_status":true,"modules":{"ai":true,"bricks":false,"woocommerce":true},"operator":true,"pending_approvals":0,"plugin":{"name":"Classic Monks Pro","version":"2.6.0-dev"},"read_only":["get-posts","get-site-snapshot","list-plugin-versions","get-http-status","get-error-log-since","verify-core-checksums","verify-plugin-checksums","list-post-types","get-post-by-id","get-terms","get-media","get-post-meta","list-revisions","get-acf-fields","get-users","get-comments","get-features","get-settings-schema","get-settings","list-ai-activity","list-pending-approvals","get-404-report","get-search-report","get-unused-media-report","get-login-security-report","get-2fa-report","list-products","get-store-overview","get-hq-status"],"scope":"full"}',0,'ok','Answered in 0.0 s.',1798533615,1,1798533615,'{"issuer":"http://127.0.0.1:10001","token_endpoint":"http://127.0.0.1:10001/wp-json/classic-monks/v1/oauth/token","revocation_endpoint":"http://127.0.0.1:10001/wp-json/classic-monks/v1/oauth/revoke","client_id":"cmc_test_2"}',1,NULL);
INSERT INTO sites VALUES(2,'http://127.0.0.1:10002','Test Site','classic_monks','http://127.0.0.1:10002/wp-json/classic-monks/v1/mcp','{"issuer":"http://127.0.0.1:10002/classic-monks/v1","token_endpoint":"http://127.0.0.1:10002/wp-json/classic-monks/v1/oauth/token","revocation_endpoint":"http://127.0.0.1:10002/wp-json/classic-monks/v1/oauth/revoke","client_id":"cmc_test_1"}',NULL,'7.1.3','8.4.26','2.6.0-dev','{"abilities":["get-posts","update-post","get-site-snapshot","list-plugin-versions","update-plugin","rollback-plugin","activate-plugin","deactivate-plugin","uninstall-plugin","set-plugin-auto-update","install-plugin","install-zip","get-http-status","get-error-log-since","verify-core-checksums","verify-plugin-checksums","list-post-types","get-post-by-id","get-terms","get-media","create-post","delete-post","import-media-from-url","get-post-meta","list-revisions","restore-revision","untrash-post","upload-media","update-media","replace-media","restore-replaced-media","trash-media","restore-media","get-acf-fields","update-acf-fields","get-users","create-user","update-user","delete-user","send-password-reset","get-comments","moderate-comment","reply-to-comment","create-login-link","get-features","update-features","get-settings-schema","get-settings","update-settings","list-ai-activity","undo-operation","list-pending-approvals","get-404-report","get-search-report","get-unused-media-report","get-login-security-report","get-2fa-report","list-products","get-store-overview","update-products","get-hq-status"],"approvals":true,"connector":{"hosts":[{"connector":"1.1.0","name":"Classic Monks Pro","version":"2.6.0-dev"},{"connector":"1.1.0","name":"WP Sites HQ","version":"1.0.0"}],"version":"1.1.0"},"degraded":false,"environment":"local","hq_status":true,"modules":{"ai":true,"bricks":false,"woocommerce":true},"operator":true,"pending_approvals":0,"plugin":{"name":"Classic Monks Pro","version":"2.6.0-dev"},"read_only":["get-posts","get-site-snapshot","list-plugin-versions","get-http-status","get-error-log-since","verify-core-checksums","verify-plugin-checksums","list-post-types","get-post-by-id","get-terms","get-media","get-post-meta","list-revisions","get-acf-fields","get-users","get-comments","get-features","get-settings-schema","get-settings","list-ai-activity","list-pending-approvals","get-404-report","get-search-report","get-unused-media-report","get-login-security-report","get-2fa-report","list-products","get-store-overview","get-hq-status"],"scope":"full"}',0,'ok','Answered in 0.0 s.',1798533615,NULL,1798533615,NULL,1,NULL);
INSERT INTO sites VALUES(3,'http://127.0.0.1:10003','Test Site','basic','http://127.0.0.1:10003/wp-json/',NULL,'admin','7.1.4','8.4.26',NULL,'{"activate_plugins":true,"edit_posts":true,"install_plugins":true,"manage_options":true,"roles":["administrator"],"user":"admin"}',0,'ok','Answered in 0.0 s.',1798533615,NULL,1798533615,NULL,2,NULL);
INSERT INTO sites VALUES(4,'http://127.0.0.1:10004','Test Site','classic_monks','http://127.0.0.1:10004/wp-json/classic-monks/v1/mcp','{"issuer":"http://127.0.0.1:10004","token_endpoint":"http://127.0.0.1:10004/wp-json/classic-monks/v1/oauth/token","revocation_endpoint":"http://127.0.0.1:10004/wp-json/classic-monks/v1/oauth/revoke","client_id":"cmc_test_1"}',NULL,'7.1.3','8.4.26','2.6.0-dev','{"abilities":["get-posts","update-post","get-site-snapshot","list-plugin-versions","update-plugin","rollback-plugin","activate-plugin","deactivate-plugin","uninstall-plugin","set-plugin-auto-update","install-plugin","install-zip","get-http-status","get-error-log-since","verify-core-checksums","verify-plugin-checksums","list-post-types","get-post-by-id","get-terms","get-media","create-post","delete-post","import-media-from-url","get-post-meta","list-revisions","restore-revision","untrash-post","upload-media","update-media","replace-media","restore-replaced-media","trash-media","restore-media","get-acf-fields","update-acf-fields","get-users","create-user","update-user","delete-user","send-password-reset","get-comments","moderate-comment","reply-to-comment","create-login-link","get-features","update-features","get-settings-schema","get-settings","update-settings","list-ai-activity","undo-operation","list-pending-approvals","get-404-report","get-search-report","get-unused-media-report","get-login-security-report","get-2fa-report","list-products","get-store-overview","update-products","get-hq-status"],"approvals":true,"connector":{"hosts":[{"connector":"1.1.0","name":"Classic Monks Pro","version":"2.6.0-dev"},{"connector":"1.1.0","name":"WP Sites HQ","version":"1.0.0"}],"version":"1.1.0"},"degraded":false,"environment":"local","hq_status":true,"modules":{"ai":true,"bricks":false,"woocommerce":true},"operator":true,"pending_approvals":0,"plugin":{"name":"Classic Monks Pro","version":"2.6.0-dev"},"read_only":["get-posts","get-site-snapshot","list-plugin-versions","get-http-status","get-error-log-since","verify-core-checksums","verify-plugin-checksums","list-post-types","get-post-by-id","get-terms","get-media","get-post-meta","list-revisions","get-acf-fields","get-users","get-comments","get-features","get-settings-schema","get-settings","list-ai-activity","list-pending-approvals","get-404-report","get-search-report","get-unused-media-report","get-login-security-report","get-2fa-report","list-products","get-store-overview","get-hq-status"],"scope":"full"}',1,'down','The site had an error answering. Try again in a minute.',1798533624,NULL,1798533615,NULL,NULL,NULL);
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
INSERT INTO site_notes VALUES(1,1,unistr('Call Ana before a big update.\u000aShe is in from 9.'),1798533615);
INSERT INTO site_notes VALUES(2,3,'It''s the "old" host; moves in spring.',1798533615);
CREATE TABLE inventory (
    site_id    INTEGER PRIMARY KEY REFERENCES sites (id) ON DELETE CASCADE,
    snapshot   TEXT NOT NULL,
    fetched_at INTEGER NOT NULL DEFAULT (unixepoch())
) STRICT;
INSERT INTO inventory VALUES(1,'{"wordpress":"7.1.3","wordpress_update":null,"plugins":[{"id":"woocommerce/woocommerce.php","name":"WooCommerce","version":"10.3.0","active":true,"auto_update":false,"update":null}],"themes":[{"id":"twentytwentyfive","name":"Twenty Twenty-Five","version":"1.2","active":true,"auto_update":false,"update":null}],"translations":0,"updates_known":true,"needs_credentials":false}',1798533625);
INSERT INTO inventory VALUES(2,'{"wordpress":"7.1.3","wordpress_update":null,"plugins":[{"id":"woocommerce/woocommerce.php","name":"WooCommerce","version":"10.2.0","active":true,"auto_update":false,"update":"10.3.0"}],"themes":[{"id":"twentytwentyfive","name":"Twenty Twenty-Five","version":"1.2","active":true,"auto_update":false,"update":null}],"translations":0,"updates_known":true,"needs_credentials":false}',1798533625);
INSERT INTO inventory VALUES(3,'{"wordpress":"7.1.4","wordpress_update":null,"plugins":[{"id":"woocommerce/woocommerce.php","name":"WooCommerce","version":"10.2.0","active":true,"auto_update":null,"update":null}],"themes":[{"id":"twentytwentyfive","name":"Twenty Twenty-Five","version":"1.2","active":true,"auto_update":null,"update":null}],"translations":0,"updates_known":false,"needs_credentials":false}',1798533619);
INSERT INTO inventory VALUES(4,'{"wordpress":"7.1.3","wordpress_update":null,"plugins":[{"id":"woocommerce/woocommerce.php","name":"WooCommerce","version":"10.2.0","active":true,"auto_update":false,"update":"10.3.0"}],"themes":[{"id":"twentytwentyfive","name":"Twenty Twenty-Five","version":"1.2","active":true,"auto_update":false,"update":null}],"translations":0,"updates_known":true,"needs_credentials":false}',1798533621);
CREATE TABLE jobs (
    id          INTEGER PRIMARY KEY,
    title       TEXT NOT NULL,
    created_at  INTEGER NOT NULL DEFAULT (unixepoch()),
    finished_at INTEGER
, proposed_by TEXT NOT NULL DEFAULT 'human'
    CHECK (proposed_by IN ('human', 'agent')), confirmed_at INTEGER, declined_at INTEGER, agent_app TEXT) STRICT;
INSERT INTO jobs VALUES(1,'Update WooCommerce',1798533625,1798533625,'human',1798533625,NULL,NULL);
INSERT INTO jobs VALUES(2,'Update WooCommerce on staging',1798533625,1798533625,'human',1798533625,NULL,NULL);
INSERT INTO jobs VALUES(3,'Publish "Closed on Monday"',1798533625,1798533625,'human',1798533625,NULL,NULL);
INSERT INTO jobs VALUES(4,'Update WordPress on the bakery',1798533625,NULL,'agent',NULL,NULL,'Claude');
INSERT INTO jobs VALUES(5,'Update the bike shop',1798533625,1798533625,'agent',NULL,1798533625,'Cursor');
INSERT INTO jobs VALUES(6,'Nobody answered this one',1796805625,NULL,'agent',NULL,NULL,NULL);
INSERT INTO jobs VALUES(7,'Update everything',1798533626,NULL,'human',1798533626,NULL,NULL);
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
INSERT INTO activity VALUES(1,1798533625,'human',1,'Test Site','Update WooCommerce','done','Updated. The site works after the update.');
INSERT INTO activity VALUES(2,1798533625,'human',2,'Test Site','Update WooCommerce','failed','The update could not be installed.');
INSERT INTO activity VALUES(3,1798533625,'human',1,'Test Site','Publish “Closed on Monday”','done','Published at http://127.0.0.1:10001/?p=101');
INSERT INTO activity VALUES(4,1798533625,'human',3,'Test Site','Publish “Closed on Monday”','done','Published at http://127.0.0.1:10003/?p=101');
INSERT INTO activity VALUES(5,1798533625,'agent',NULL,'','Proposed a plan: Update WordPress on the bakery','waiting','1 change on 1 site. Waiting for you to confirm it under AI.');
INSERT INTO activity VALUES(6,1798533625,'agent',NULL,'','Proposed a plan: Update the bike shop','waiting','1 change on 1 site. Waiting for you to confirm it under AI.');
INSERT INTO activity VALUES(7,1798533625,'human',NULL,'','Declined the plan: Update the bike shop','done','Proposed by an AI agent. Nothing changed.');
INSERT INTO activity VALUES(8,1798533625,'agent',NULL,'','Proposed a plan: Nobody answered this one','waiting','1 change on 1 site. Waiting for you to confirm it under AI.');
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
INSERT INTO lookups VALUES('core/7.1.3',1798533617,'{"name":null,"vulnerability":null}');
INSERT INTO lookups VALUES('plugin/woocommerce',1798533617,'{"closed":0,"latest":"1","name":"WooCommerce","vulnerability":[{"name":"WooCommerce < 10.3","operator":{"max_operator":"lt","max_version":"10.3.0","unfixed":"0"},"source":[{"id":"CVE-0000-1","link":"https://example.com/hole","name":"Made up"}]}]}');
INSERT INTO lookups VALUES('theme/twentytwentyfive',1798533617,'{"name":null,"vulnerability":null}');
INSERT INTO lookups VALUES('core/7.1.4',1798533621,'{"name":null,"vulnerability":null}');
CREATE TABLE security (
    site_id    INTEGER PRIMARY KEY REFERENCES sites (id) ON DELETE CASCADE,
    checked_at INTEGER NOT NULL,
    report     TEXT NOT NULL
) STRICT;
INSERT INTO security VALUES(1,1798533617,'{"site_id":1,"checked_at":1798533617,"vulnerabilities":[{"kind":"plugin","id":"woocommerce/woocommerce.php","name":"WooCommerce","installed":"10.2.0","title":"Made up","severity":null,"fixed_in":"10.3.0","link":"https://example.com/hole"}],"abandoned":[{"id":"woocommerce/woocommerce.php","name":"WooCommerce","version":"10.2.0","last_updated":1,"closed":false,"reason":null}],"checksums":{"checked":2,"not_verifiable":[],"changed":[]},"notes":[]}');
INSERT INTO security VALUES(2,1798533619,'{"site_id":2,"checked_at":1798533619,"vulnerabilities":[{"kind":"plugin","id":"woocommerce/woocommerce.php","name":"WooCommerce","installed":"10.2.0","title":"Made up","severity":null,"fixed_in":"10.3.0","link":"https://example.com/hole"}],"abandoned":[{"id":"woocommerce/woocommerce.php","name":"WooCommerce","version":"10.2.0","last_updated":1,"closed":false,"reason":null}],"checksums":{"checked":2,"not_verifiable":[],"changed":[]},"notes":[]}');
INSERT INTO security VALUES(3,1798533621,'{"site_id":3,"checked_at":1798533621,"vulnerabilities":[{"kind":"plugin","id":"woocommerce/woocommerce.php","name":"WooCommerce","installed":"10.2.0","title":"Made up","severity":null,"fixed_in":"10.3.0","link":"https://example.com/hole"}],"abandoned":[{"id":"woocommerce/woocommerce.php","name":"WooCommerce","version":"10.2.0","last_updated":1,"closed":false,"reason":null}],"checksums":null,"notes":["Checksums need the WP Sites HQ plugin, Classic Monks or Classic Monks Pro on the site."]}');
INSERT INTO security VALUES(4,1798533623,'{"site_id":4,"checked_at":1798533623,"vulnerabilities":[{"kind":"plugin","id":"woocommerce/woocommerce.php","name":"WooCommerce","installed":"10.2.0","title":"Made up","severity":null,"fixed_in":"10.3.0","link":"https://example.com/hole"}],"abandoned":[{"id":"woocommerce/woocommerce.php","name":"WooCommerce","version":"10.2.0","last_updated":1,"closed":false,"reason":null}],"checksums":{"checked":2,"not_verifiable":[],"changed":[]},"notes":[]}');
CREATE TABLE uptime (
    site_id INTEGER NOT NULL REFERENCES sites (id) ON DELETE CASCADE,
    at      INTEGER NOT NULL DEFAULT (unixepoch()),
    up      INTEGER NOT NULL,
    status  INTEGER NOT NULL,
    ms      INTEGER NOT NULL,
    error   TEXT NOT NULL DEFAULT ''
) STRICT;
INSERT INTO uptime VALUES(1,1798533617,1,200,1,'');
INSERT INTO uptime VALUES(2,1798533619,1,200,1,'');
INSERT INTO uptime VALUES(3,1798533621,1,200,1,'');
INSERT INTO uptime VALUES(4,1798533623,1,200,1,'');
INSERT INTO uptime VALUES(4,1798533623,0,503,0,'The home page answered 503.');
INSERT INTO uptime VALUES(1,1798360825,1,200,80,'');
INSERT INTO uptime VALUES(1,1798361125,1,200,81,'');
INSERT INTO uptime VALUES(1,1798361425,1,200,82,'');
INSERT INTO uptime VALUES(1,1798361725,1,200,83,'');
INSERT INTO uptime VALUES(1,1798362025,1,200,84,'');
INSERT INTO uptime VALUES(1,1798362325,1,200,85,'');
INSERT INTO uptime VALUES(1,1798362625,1,200,86,'');
INSERT INTO uptime VALUES(1,1798362925,1,200,87,'');
INSERT INTO uptime VALUES(1,1798363225,1,200,88,'');
INSERT INTO uptime VALUES(1,1798363525,1,200,89,'');
INSERT INTO uptime VALUES(1,1798363825,1,200,90,'');
INSERT INTO uptime VALUES(1,1798364125,1,200,91,'');
INSERT INTO uptime VALUES(1,1798364425,1,200,92,'');
INSERT INTO uptime VALUES(1,1798364725,1,200,93,'');
INSERT INTO uptime VALUES(1,1798365025,1,200,94,'');
INSERT INTO uptime VALUES(1,1798365325,1,200,95,'');
INSERT INTO uptime VALUES(1,1798365625,1,200,96,'');
INSERT INTO uptime VALUES(1,1798365925,1,200,97,'');
INSERT INTO uptime VALUES(1,1798366225,1,200,98,'');
INSERT INTO uptime VALUES(1,1798366526,1,200,99,'');
INSERT INTO uptime VALUES(1,1798366826,1,200,100,'');
INSERT INTO uptime VALUES(1,1798367126,1,200,101,'');
INSERT INTO uptime VALUES(1,1798367426,1,200,102,'');
INSERT INTO uptime VALUES(1,1798367726,1,200,103,'');
INSERT INTO uptime VALUES(1,1798368026,1,200,104,'');
INSERT INTO uptime VALUES(1,1798368326,1,200,105,'');
INSERT INTO uptime VALUES(1,1798368626,1,200,106,'');
INSERT INTO uptime VALUES(1,1798368926,1,200,107,'');
INSERT INTO uptime VALUES(1,1798369226,1,200,108,'');
INSERT INTO uptime VALUES(1,1798369526,1,200,109,'');
INSERT INTO uptime VALUES(1,1798369826,1,200,110,'');
INSERT INTO uptime VALUES(1,1798370126,1,200,111,'');
INSERT INTO uptime VALUES(1,1798370426,1,200,112,'');
INSERT INTO uptime VALUES(1,1798370726,1,200,113,'');
INSERT INTO uptime VALUES(1,1798371026,1,200,114,'');
INSERT INTO uptime VALUES(1,1798371326,1,200,115,'');
INSERT INTO uptime VALUES(1,1798371626,1,200,116,'');
INSERT INTO uptime VALUES(1,1798371926,1,200,117,'');
INSERT INTO uptime VALUES(1,1798372226,1,200,118,'');
INSERT INTO uptime VALUES(1,1798372526,1,200,119,'');
INSERT INTO uptime VALUES(1,1798372826,1,200,80,'');
INSERT INTO uptime VALUES(1,1798373126,1,200,81,'');
INSERT INTO uptime VALUES(1,1798373426,1,200,82,'');
INSERT INTO uptime VALUES(1,1798373726,1,200,83,'');
INSERT INTO uptime VALUES(1,1798374026,1,200,84,'');
INSERT INTO uptime VALUES(1,1798374326,1,200,85,'');
INSERT INTO uptime VALUES(1,1798374626,1,200,86,'');
INSERT INTO uptime VALUES(1,1798374926,1,200,87,'');
INSERT INTO uptime VALUES(1,1798375226,1,200,88,'');
INSERT INTO uptime VALUES(1,1798375526,1,200,89,'');
INSERT INTO uptime VALUES(1,1798375826,1,200,90,'');
INSERT INTO uptime VALUES(1,1798376126,1,200,91,'');
INSERT INTO uptime VALUES(1,1798376426,1,200,92,'');
INSERT INTO uptime VALUES(1,1798376726,1,200,93,'');
INSERT INTO uptime VALUES(1,1798377026,1,200,94,'');
INSERT INTO uptime VALUES(1,1798377326,1,200,95,'');
INSERT INTO uptime VALUES(1,1798377626,1,200,96,'');
INSERT INTO uptime VALUES(1,1798377926,1,200,97,'');
INSERT INTO uptime VALUES(1,1798378226,1,200,98,'');
INSERT INTO uptime VALUES(1,1798378526,1,200,99,'');
INSERT INTO uptime VALUES(1,1798378826,1,200,100,'');
INSERT INTO uptime VALUES(1,1798379126,1,200,101,'');
INSERT INTO uptime VALUES(1,1798379426,1,200,102,'');
INSERT INTO uptime VALUES(1,1798379726,1,200,103,'');
INSERT INTO uptime VALUES(1,1798380026,1,200,104,'');
INSERT INTO uptime VALUES(1,1798380326,1,200,105,'');
INSERT INTO uptime VALUES(1,1798380626,1,200,106,'');
INSERT INTO uptime VALUES(1,1798380926,1,200,107,'');
INSERT INTO uptime VALUES(1,1798381226,1,200,108,'');
INSERT INTO uptime VALUES(1,1798381526,1,200,109,'');
INSERT INTO uptime VALUES(1,1798381826,1,200,110,'');
INSERT INTO uptime VALUES(1,1798382126,1,200,111,'');
INSERT INTO uptime VALUES(1,1798382426,1,200,112,'');
INSERT INTO uptime VALUES(1,1798382726,1,200,113,'');
INSERT INTO uptime VALUES(1,1798383026,1,200,114,'');
INSERT INTO uptime VALUES(1,1798383326,1,200,115,'');
INSERT INTO uptime VALUES(1,1798383626,1,200,116,'');
INSERT INTO uptime VALUES(1,1798383926,1,200,117,'');
INSERT INTO uptime VALUES(1,1798384226,1,200,118,'');
INSERT INTO uptime VALUES(1,1798384526,1,200,119,'');
INSERT INTO uptime VALUES(1,1798384826,1,200,80,'');
INSERT INTO uptime VALUES(1,1798385126,1,200,81,'');
INSERT INTO uptime VALUES(1,1798385426,1,200,82,'');
INSERT INTO uptime VALUES(1,1798385726,1,200,83,'');
INSERT INTO uptime VALUES(1,1798386026,1,200,84,'');
INSERT INTO uptime VALUES(1,1798386326,1,200,85,'');
INSERT INTO uptime VALUES(1,1798386626,1,200,86,'');
INSERT INTO uptime VALUES(1,1798386926,1,200,87,'');
INSERT INTO uptime VALUES(1,1798387226,1,200,88,'');
INSERT INTO uptime VALUES(1,1798387526,1,200,89,'');
INSERT INTO uptime VALUES(1,1798387826,1,200,90,'');
INSERT INTO uptime VALUES(1,1798388126,1,200,91,'');
INSERT INTO uptime VALUES(1,1798388426,1,200,92,'');
INSERT INTO uptime VALUES(1,1798388726,1,200,93,'');
INSERT INTO uptime VALUES(1,1798389026,1,200,94,'');
INSERT INTO uptime VALUES(1,1798389326,1,200,95,'');
INSERT INTO uptime VALUES(1,1798389626,1,200,96,'');
INSERT INTO uptime VALUES(1,1798389926,1,200,97,'');
INSERT INTO uptime VALUES(1,1798390226,1,200,98,'');
INSERT INTO uptime VALUES(1,1798390526,1,200,99,'');
INSERT INTO uptime VALUES(1,1798414826,1,200,100,'');
INSERT INTO uptime VALUES(1,1798415126,1,200,101,'');
INSERT INTO uptime VALUES(1,1798415426,1,200,102,'');
INSERT INTO uptime VALUES(1,1798415726,1,200,103,'');
INSERT INTO uptime VALUES(1,1798416026,1,200,104,'');
INSERT INTO uptime VALUES(1,1798416326,1,200,105,'');
INSERT INTO uptime VALUES(1,1798416626,1,200,106,'');
INSERT INTO uptime VALUES(1,1798416926,1,200,107,'');
INSERT INTO uptime VALUES(1,1798417226,1,200,108,'');
INSERT INTO uptime VALUES(1,1798417526,1,200,109,'');
INSERT INTO uptime VALUES(1,1798417826,1,200,110,'');
INSERT INTO uptime VALUES(1,1798418126,1,200,111,'');
INSERT INTO uptime VALUES(1,1798418426,1,200,112,'');
INSERT INTO uptime VALUES(1,1798418726,1,200,113,'');
INSERT INTO uptime VALUES(1,1798419026,1,200,114,'');
INSERT INTO uptime VALUES(1,1798419326,1,200,115,'');
INSERT INTO uptime VALUES(1,1798419626,1,200,116,'');
INSERT INTO uptime VALUES(1,1798419926,1,200,117,'');
INSERT INTO uptime VALUES(1,1798420226,1,200,118,'');
INSERT INTO uptime VALUES(1,1798420526,1,200,119,'');
INSERT INTO uptime VALUES(1,1798420826,1,200,80,'');
INSERT INTO uptime VALUES(1,1798421126,1,200,81,'');
INSERT INTO uptime VALUES(1,1798421426,1,200,82,'');
INSERT INTO uptime VALUES(1,1798421726,1,200,83,'');
INSERT INTO uptime VALUES(1,1798422026,1,200,84,'');
INSERT INTO uptime VALUES(1,1798422326,1,200,85,'');
INSERT INTO uptime VALUES(1,1798422626,1,200,86,'');
INSERT INTO uptime VALUES(1,1798422926,1,200,87,'');
INSERT INTO uptime VALUES(1,1798423226,1,200,88,'');
INSERT INTO uptime VALUES(1,1798423526,1,200,89,'');
INSERT INTO uptime VALUES(1,1798423826,1,200,90,'');
INSERT INTO uptime VALUES(1,1798424126,1,200,91,'');
INSERT INTO uptime VALUES(1,1798424426,1,200,92,'');
INSERT INTO uptime VALUES(1,1798424726,1,200,93,'');
INSERT INTO uptime VALUES(1,1798425026,1,200,94,'');
INSERT INTO uptime VALUES(1,1798425326,1,200,95,'');
INSERT INTO uptime VALUES(1,1798425626,1,200,96,'');
INSERT INTO uptime VALUES(1,1798425926,1,200,97,'');
INSERT INTO uptime VALUES(1,1798426226,1,200,98,'');
INSERT INTO uptime VALUES(1,1798426526,1,200,99,'');
INSERT INTO uptime VALUES(1,1798426826,1,200,100,'');
INSERT INTO uptime VALUES(1,1798427126,1,200,101,'');
INSERT INTO uptime VALUES(1,1798427426,1,200,102,'');
INSERT INTO uptime VALUES(1,1798427726,1,200,103,'');
INSERT INTO uptime VALUES(1,1798428026,1,200,104,'');
INSERT INTO uptime VALUES(1,1798428326,1,200,105,'');
INSERT INTO uptime VALUES(1,1798428626,1,200,106,'');
INSERT INTO uptime VALUES(1,1798428926,1,200,107,'');
INSERT INTO uptime VALUES(1,1798429226,1,200,108,'');
INSERT INTO uptime VALUES(1,1798429526,1,200,109,'');
INSERT INTO uptime VALUES(1,1798429826,1,200,110,'');
INSERT INTO uptime VALUES(1,1798430126,1,200,111,'');
INSERT INTO uptime VALUES(1,1798430426,1,200,112,'');
INSERT INTO uptime VALUES(1,1798430726,1,200,113,'');
INSERT INTO uptime VALUES(1,1798431026,1,200,114,'');
INSERT INTO uptime VALUES(1,1798431326,1,200,115,'');
INSERT INTO uptime VALUES(1,1798431626,1,200,116,'');
INSERT INTO uptime VALUES(1,1798431926,1,200,117,'');
INSERT INTO uptime VALUES(1,1798432226,1,200,118,'');
INSERT INTO uptime VALUES(1,1798432526,1,200,119,'');
INSERT INTO uptime VALUES(1,1798432826,1,200,80,'');
INSERT INTO uptime VALUES(1,1798433126,1,200,81,'');
INSERT INTO uptime VALUES(1,1798433426,1,200,82,'');
INSERT INTO uptime VALUES(1,1798433726,1,200,83,'');
INSERT INTO uptime VALUES(1,1798434026,1,200,84,'');
INSERT INTO uptime VALUES(1,1798434326,1,200,85,'');
INSERT INTO uptime VALUES(1,1798434626,1,200,86,'');
INSERT INTO uptime VALUES(1,1798434926,1,200,87,'');
INSERT INTO uptime VALUES(1,1798435226,1,200,88,'');
INSERT INTO uptime VALUES(1,1798435526,1,200,89,'');
INSERT INTO uptime VALUES(1,1798435826,1,200,90,'');
INSERT INTO uptime VALUES(1,1798436126,1,200,91,'');
INSERT INTO uptime VALUES(1,1798436426,1,200,92,'');
INSERT INTO uptime VALUES(1,1798436726,1,200,93,'');
INSERT INTO uptime VALUES(1,1798437026,1,200,94,'');
INSERT INTO uptime VALUES(1,1798437326,1,200,95,'');
INSERT INTO uptime VALUES(1,1798437626,1,200,96,'');
INSERT INTO uptime VALUES(1,1798437926,1,200,97,'');
INSERT INTO uptime VALUES(1,1798438226,1,200,98,'');
INSERT INTO uptime VALUES(1,1798438526,1,200,99,'');
INSERT INTO uptime VALUES(1,1798438826,1,200,100,'');
INSERT INTO uptime VALUES(1,1798439126,1,200,101,'');
INSERT INTO uptime VALUES(1,1798439426,1,200,102,'');
INSERT INTO uptime VALUES(1,1798439726,1,200,103,'');
INSERT INTO uptime VALUES(1,1798440026,1,200,104,'');
INSERT INTO uptime VALUES(1,1798440326,1,200,105,'');
INSERT INTO uptime VALUES(1,1798440626,1,200,106,'');
INSERT INTO uptime VALUES(1,1798440926,1,200,107,'');
INSERT INTO uptime VALUES(1,1798441226,1,200,108,'');
INSERT INTO uptime VALUES(1,1798441526,1,200,109,'');
INSERT INTO uptime VALUES(1,1798441826,1,200,110,'');
INSERT INTO uptime VALUES(1,1798442126,1,200,111,'');
INSERT INTO uptime VALUES(1,1798442426,1,200,112,'');
INSERT INTO uptime VALUES(1,1798442726,1,200,113,'');
INSERT INTO uptime VALUES(1,1798443026,1,200,114,'');
INSERT INTO uptime VALUES(1,1798443326,1,200,115,'');
INSERT INTO uptime VALUES(1,1798443626,1,200,116,'');
INSERT INTO uptime VALUES(1,1798443926,1,200,117,'');
INSERT INTO uptime VALUES(1,1798444226,1,200,118,'');
INSERT INTO uptime VALUES(1,1798444526,1,200,119,'');
INSERT INTO uptime VALUES(1,1798444826,1,200,80,'');
INSERT INTO uptime VALUES(1,1798445126,1,200,81,'');
INSERT INTO uptime VALUES(1,1798445426,1,200,82,'');
INSERT INTO uptime VALUES(1,1798445726,1,200,83,'');
INSERT INTO uptime VALUES(1,1798446026,1,200,84,'');
INSERT INTO uptime VALUES(1,1798446326,1,200,85,'');
INSERT INTO uptime VALUES(1,1798446626,1,200,86,'');
INSERT INTO uptime VALUES(1,1798446926,1,200,87,'');
INSERT INTO uptime VALUES(1,1798447226,1,200,88,'');
INSERT INTO uptime VALUES(1,1798447526,1,200,89,'');
INSERT INTO uptime VALUES(1,1798447826,1,200,90,'');
INSERT INTO uptime VALUES(1,1798448126,1,200,91,'');
INSERT INTO uptime VALUES(1,1798448426,1,200,92,'');
INSERT INTO uptime VALUES(1,1798448726,1,200,93,'');
INSERT INTO uptime VALUES(1,1798449026,1,200,94,'');
INSERT INTO uptime VALUES(1,1798449326,1,200,95,'');
INSERT INTO uptime VALUES(1,1798449626,1,200,96,'');
INSERT INTO uptime VALUES(1,1798449926,1,200,97,'');
INSERT INTO uptime VALUES(1,1798450226,1,200,98,'');
INSERT INTO uptime VALUES(1,1798450526,1,200,99,'');
INSERT INTO uptime VALUES(1,1798450826,0,503,100,'The home page answered 503.');
INSERT INTO uptime VALUES(1,1798451126,0,503,101,'The home page answered 503.');
INSERT INTO uptime VALUES(1,1798451426,0,503,102,'The home page answered 503.');
INSERT INTO uptime VALUES(1,1798451726,1,200,103,'');
INSERT INTO uptime VALUES(1,1798452026,1,200,104,'');
INSERT INTO uptime VALUES(1,1798452326,1,200,105,'');
INSERT INTO uptime VALUES(1,1798452626,1,200,106,'');
INSERT INTO uptime VALUES(1,1798452926,1,200,107,'');
INSERT INTO uptime VALUES(1,1798453226,1,200,108,'');
INSERT INTO uptime VALUES(1,1798453526,1,200,109,'');
INSERT INTO uptime VALUES(1,1798453826,1,200,110,'');
INSERT INTO uptime VALUES(1,1798454126,1,200,111,'');
INSERT INTO uptime VALUES(1,1798454426,1,200,112,'');
INSERT INTO uptime VALUES(1,1798454726,1,200,113,'');
INSERT INTO uptime VALUES(1,1798455026,1,200,114,'');
INSERT INTO uptime VALUES(1,1798455326,1,200,115,'');
INSERT INTO uptime VALUES(1,1798455626,1,200,116,'');
INSERT INTO uptime VALUES(1,1798455926,1,200,117,'');
INSERT INTO uptime VALUES(1,1798456226,1,200,118,'');
INSERT INTO uptime VALUES(1,1798456526,1,200,119,'');
INSERT INTO uptime VALUES(1,1798456826,1,200,80,'');
INSERT INTO uptime VALUES(1,1798457126,1,200,81,'');
INSERT INTO uptime VALUES(1,1798457426,1,200,82,'');
INSERT INTO uptime VALUES(1,1798457726,1,200,83,'');
INSERT INTO uptime VALUES(1,1798458026,1,200,84,'');
INSERT INTO uptime VALUES(1,1798458326,1,200,85,'');
INSERT INTO uptime VALUES(1,1798458626,1,200,86,'');
INSERT INTO uptime VALUES(1,1798458926,1,200,87,'');
INSERT INTO uptime VALUES(1,1798459226,1,200,88,'');
INSERT INTO uptime VALUES(1,1798459526,1,200,89,'');
INSERT INTO uptime VALUES(1,1798459826,1,200,90,'');
INSERT INTO uptime VALUES(1,1798460126,1,200,91,'');
INSERT INTO uptime VALUES(1,1798460426,1,200,92,'');
INSERT INTO uptime VALUES(1,1798460726,1,200,93,'');
INSERT INTO uptime VALUES(1,1798461026,1,200,94,'');
INSERT INTO uptime VALUES(1,1798461326,1,200,95,'');
INSERT INTO uptime VALUES(1,1798461626,1,200,96,'');
INSERT INTO uptime VALUES(1,1798461926,1,200,97,'');
INSERT INTO uptime VALUES(1,1798462226,1,200,98,'');
INSERT INTO uptime VALUES(1,1798462526,1,200,99,'');
INSERT INTO uptime VALUES(1,1798462826,1,200,100,'');
INSERT INTO uptime VALUES(1,1798463126,1,200,101,'');
INSERT INTO uptime VALUES(1,1798463426,1,200,102,'');
INSERT INTO uptime VALUES(1,1798463726,1,200,103,'');
INSERT INTO uptime VALUES(1,1798464026,1,200,104,'');
INSERT INTO uptime VALUES(1,1798464326,1,200,105,'');
INSERT INTO uptime VALUES(1,1798464626,1,200,106,'');
INSERT INTO uptime VALUES(1,1798464926,1,200,107,'');
INSERT INTO uptime VALUES(1,1798465226,1,200,108,'');
INSERT INTO uptime VALUES(1,1798465526,1,200,109,'');
INSERT INTO uptime VALUES(1,1798465826,1,200,110,'');
INSERT INTO uptime VALUES(1,1798466126,1,200,111,'');
INSERT INTO uptime VALUES(1,1798466426,1,200,112,'');
INSERT INTO uptime VALUES(1,1798466726,1,200,113,'');
INSERT INTO uptime VALUES(1,1798467026,1,200,114,'');
INSERT INTO uptime VALUES(1,1798467326,1,200,115,'');
INSERT INTO uptime VALUES(1,1798467626,1,200,116,'');
INSERT INTO uptime VALUES(1,1798467926,1,200,117,'');
INSERT INTO uptime VALUES(1,1798468226,1,200,118,'');
INSERT INTO uptime VALUES(1,1798468526,1,200,119,'');
INSERT INTO uptime VALUES(1,1798468826,1,200,80,'');
INSERT INTO uptime VALUES(1,1798469126,1,200,81,'');
INSERT INTO uptime VALUES(1,1798469426,1,200,82,'');
INSERT INTO uptime VALUES(1,1798469726,1,200,83,'');
INSERT INTO uptime VALUES(1,1798470026,1,200,84,'');
INSERT INTO uptime VALUES(1,1798470326,1,200,85,'');
INSERT INTO uptime VALUES(1,1798470626,1,200,86,'');
INSERT INTO uptime VALUES(1,1798470926,1,200,87,'');
INSERT INTO uptime VALUES(1,1798471226,1,200,88,'');
INSERT INTO uptime VALUES(1,1798471526,1,200,89,'');
INSERT INTO uptime VALUES(1,1798471826,1,200,90,'');
INSERT INTO uptime VALUES(1,1798472126,1,200,91,'');
INSERT INTO uptime VALUES(1,1798472426,1,200,92,'');
INSERT INTO uptime VALUES(1,1798472726,1,200,93,'');
INSERT INTO uptime VALUES(1,1798473026,1,200,94,'');
INSERT INTO uptime VALUES(1,1798473326,1,200,95,'');
INSERT INTO uptime VALUES(1,1798473626,1,200,96,'');
INSERT INTO uptime VALUES(1,1798473926,1,200,97,'');
INSERT INTO uptime VALUES(1,1798474226,1,200,98,'');
INSERT INTO uptime VALUES(1,1798474526,1,200,99,'');
INSERT INTO uptime VALUES(1,1798474826,1,200,100,'');
INSERT INTO uptime VALUES(1,1798475126,1,200,101,'');
INSERT INTO uptime VALUES(1,1798475426,1,200,102,'');
INSERT INTO uptime VALUES(1,1798475726,1,200,103,'');
INSERT INTO uptime VALUES(1,1798476026,1,200,104,'');
INSERT INTO uptime VALUES(1,1798476326,1,200,105,'');
INSERT INTO uptime VALUES(1,1798476626,1,200,106,'');
INSERT INTO uptime VALUES(1,1798476926,1,200,107,'');
INSERT INTO uptime VALUES(1,1798477226,1,200,108,'');
INSERT INTO uptime VALUES(1,1798477526,1,200,109,'');
INSERT INTO uptime VALUES(1,1798477826,1,200,110,'');
INSERT INTO uptime VALUES(1,1798478126,1,200,111,'');
INSERT INTO uptime VALUES(1,1798478426,1,200,112,'');
INSERT INTO uptime VALUES(1,1798478726,1,200,113,'');
INSERT INTO uptime VALUES(1,1798479026,1,200,114,'');
INSERT INTO uptime VALUES(1,1798479326,1,200,115,'');
INSERT INTO uptime VALUES(1,1798479626,1,200,116,'');
INSERT INTO uptime VALUES(1,1798479926,1,200,117,'');
INSERT INTO uptime VALUES(1,1798480226,1,200,118,'');
INSERT INTO uptime VALUES(1,1798480526,1,200,119,'');
INSERT INTO uptime VALUES(1,1798480826,1,200,80,'');
INSERT INTO uptime VALUES(1,1798481126,1,200,81,'');
INSERT INTO uptime VALUES(1,1798481426,1,200,82,'');
INSERT INTO uptime VALUES(1,1798481726,1,200,83,'');
INSERT INTO uptime VALUES(1,1798482026,1,200,84,'');
INSERT INTO uptime VALUES(1,1798482326,1,200,85,'');
INSERT INTO uptime VALUES(1,1798482626,1,200,86,'');
INSERT INTO uptime VALUES(1,1798482926,1,200,87,'');
INSERT INTO uptime VALUES(1,1798483226,1,200,88,'');
INSERT INTO uptime VALUES(1,1798483526,1,200,89,'');
INSERT INTO uptime VALUES(1,1798483826,1,200,90,'');
INSERT INTO uptime VALUES(1,1798484126,1,200,91,'');
INSERT INTO uptime VALUES(1,1798484426,1,200,92,'');
INSERT INTO uptime VALUES(1,1798484726,1,200,93,'');
INSERT INTO uptime VALUES(1,1798485026,1,200,94,'');
INSERT INTO uptime VALUES(1,1798485326,1,200,95,'');
INSERT INTO uptime VALUES(1,1798485626,1,200,96,'');
INSERT INTO uptime VALUES(1,1798485926,1,200,97,'');
INSERT INTO uptime VALUES(1,1798486226,1,200,98,'');
INSERT INTO uptime VALUES(1,1798486526,1,200,99,'');
INSERT INTO uptime VALUES(1,1798486826,1,200,100,'');
INSERT INTO uptime VALUES(1,1798487126,1,200,101,'');
INSERT INTO uptime VALUES(1,1798487426,1,200,102,'');
INSERT INTO uptime VALUES(1,1798487726,1,200,103,'');
INSERT INTO uptime VALUES(1,1798488026,1,200,104,'');
INSERT INTO uptime VALUES(1,1798488326,1,200,105,'');
INSERT INTO uptime VALUES(1,1798488626,1,200,106,'');
INSERT INTO uptime VALUES(1,1798488926,1,200,107,'');
INSERT INTO uptime VALUES(1,1798489226,1,200,108,'');
INSERT INTO uptime VALUES(1,1798489526,1,200,109,'');
INSERT INTO uptime VALUES(1,1798489826,1,200,110,'');
INSERT INTO uptime VALUES(1,1798490126,1,200,111,'');
INSERT INTO uptime VALUES(1,1798490426,1,200,112,'');
INSERT INTO uptime VALUES(1,1798490726,1,200,113,'');
INSERT INTO uptime VALUES(1,1798491026,1,200,114,'');
INSERT INTO uptime VALUES(1,1798491326,1,200,115,'');
INSERT INTO uptime VALUES(1,1798491626,1,200,116,'');
INSERT INTO uptime VALUES(1,1798491926,1,200,117,'');
INSERT INTO uptime VALUES(1,1798492226,1,200,118,'');
INSERT INTO uptime VALUES(1,1798492526,1,200,119,'');
INSERT INTO uptime VALUES(1,1798492826,1,200,80,'');
INSERT INTO uptime VALUES(1,1798493126,1,200,81,'');
INSERT INTO uptime VALUES(1,1798493426,1,200,82,'');
INSERT INTO uptime VALUES(1,1798493726,1,200,83,'');
INSERT INTO uptime VALUES(1,1798494026,1,200,84,'');
INSERT INTO uptime VALUES(1,1798494326,1,200,85,'');
INSERT INTO uptime VALUES(1,1798494626,1,200,86,'');
INSERT INTO uptime VALUES(1,1798494926,1,200,87,'');
INSERT INTO uptime VALUES(1,1798495226,1,200,88,'');
INSERT INTO uptime VALUES(1,1798495526,1,200,89,'');
INSERT INTO uptime VALUES(1,1798495826,1,200,90,'');
INSERT INTO uptime VALUES(1,1798496126,1,200,91,'');
INSERT INTO uptime VALUES(1,1798496426,1,200,92,'');
INSERT INTO uptime VALUES(1,1798496726,1,200,93,'');
INSERT INTO uptime VALUES(1,1798497026,1,200,94,'');
INSERT INTO uptime VALUES(1,1798497326,1,200,95,'');
INSERT INTO uptime VALUES(1,1798497626,1,200,96,'');
INSERT INTO uptime VALUES(1,1798497926,1,200,97,'');
INSERT INTO uptime VALUES(1,1798498226,1,200,98,'');
INSERT INTO uptime VALUES(1,1798498526,1,200,99,'');
INSERT INTO uptime VALUES(1,1798498826,1,200,100,'');
INSERT INTO uptime VALUES(1,1798499126,1,200,101,'');
INSERT INTO uptime VALUES(1,1798499426,1,200,102,'');
INSERT INTO uptime VALUES(1,1798499726,1,200,103,'');
INSERT INTO uptime VALUES(1,1798500026,1,200,104,'');
INSERT INTO uptime VALUES(1,1798500326,1,200,105,'');
INSERT INTO uptime VALUES(1,1798500626,1,200,106,'');
INSERT INTO uptime VALUES(1,1798500926,1,200,107,'');
INSERT INTO uptime VALUES(1,1798501226,1,200,108,'');
INSERT INTO uptime VALUES(1,1798501526,1,200,109,'');
INSERT INTO uptime VALUES(1,1798501826,1,200,110,'');
INSERT INTO uptime VALUES(1,1798502126,1,200,111,'');
INSERT INTO uptime VALUES(1,1798502426,1,200,112,'');
INSERT INTO uptime VALUES(1,1798502726,1,200,113,'');
INSERT INTO uptime VALUES(1,1798503026,1,200,114,'');
INSERT INTO uptime VALUES(1,1798503326,1,200,115,'');
INSERT INTO uptime VALUES(1,1798503626,1,200,116,'');
INSERT INTO uptime VALUES(1,1798503926,1,200,117,'');
INSERT INTO uptime VALUES(1,1798504226,1,200,118,'');
INSERT INTO uptime VALUES(1,1798504526,1,200,119,'');
INSERT INTO uptime VALUES(1,1798504826,1,200,80,'');
INSERT INTO uptime VALUES(1,1798505126,1,200,81,'');
INSERT INTO uptime VALUES(1,1798505426,1,200,82,'');
INSERT INTO uptime VALUES(1,1798505726,1,200,83,'');
INSERT INTO uptime VALUES(1,1798506026,1,200,84,'');
INSERT INTO uptime VALUES(1,1798506326,1,200,85,'');
INSERT INTO uptime VALUES(1,1798506626,1,200,86,'');
INSERT INTO uptime VALUES(1,1798506926,1,200,87,'');
INSERT INTO uptime VALUES(1,1798507226,1,200,88,'');
INSERT INTO uptime VALUES(1,1798507526,1,200,89,'');
INSERT INTO uptime VALUES(1,1798507826,1,200,90,'');
INSERT INTO uptime VALUES(1,1798508126,1,200,91,'');
INSERT INTO uptime VALUES(1,1798508426,1,200,92,'');
INSERT INTO uptime VALUES(1,1798508726,1,200,93,'');
INSERT INTO uptime VALUES(1,1798509026,1,200,94,'');
INSERT INTO uptime VALUES(1,1798509326,1,200,95,'');
INSERT INTO uptime VALUES(1,1798509626,1,200,96,'');
INSERT INTO uptime VALUES(1,1798509926,1,200,97,'');
INSERT INTO uptime VALUES(1,1798510226,1,200,98,'');
INSERT INTO uptime VALUES(1,1798510526,1,200,99,'');
INSERT INTO uptime VALUES(1,1798510826,1,200,100,'');
INSERT INTO uptime VALUES(1,1798511126,1,200,101,'');
INSERT INTO uptime VALUES(1,1798511426,1,200,102,'');
INSERT INTO uptime VALUES(1,1798511726,1,200,103,'');
INSERT INTO uptime VALUES(1,1798512026,1,200,104,'');
INSERT INTO uptime VALUES(1,1798512326,1,200,105,'');
INSERT INTO uptime VALUES(1,1798512626,1,200,106,'');
INSERT INTO uptime VALUES(1,1798512926,1,200,107,'');
INSERT INTO uptime VALUES(1,1798513226,1,200,108,'');
INSERT INTO uptime VALUES(1,1798513526,1,200,109,'');
INSERT INTO uptime VALUES(1,1798513826,1,200,110,'');
INSERT INTO uptime VALUES(1,1798514126,1,200,111,'');
INSERT INTO uptime VALUES(1,1798514426,1,200,112,'');
INSERT INTO uptime VALUES(1,1798514726,1,200,113,'');
INSERT INTO uptime VALUES(1,1798515026,1,200,114,'');
INSERT INTO uptime VALUES(1,1798515326,1,200,115,'');
INSERT INTO uptime VALUES(1,1798515626,1,200,116,'');
INSERT INTO uptime VALUES(1,1798515926,1,200,117,'');
INSERT INTO uptime VALUES(1,1798516226,1,200,118,'');
INSERT INTO uptime VALUES(1,1798516526,1,200,119,'');
INSERT INTO uptime VALUES(1,1798516826,1,200,80,'');
INSERT INTO uptime VALUES(1,1798517126,1,200,81,'');
INSERT INTO uptime VALUES(1,1798517426,1,200,82,'');
INSERT INTO uptime VALUES(1,1798517726,1,200,83,'');
INSERT INTO uptime VALUES(1,1798518026,1,200,84,'');
INSERT INTO uptime VALUES(1,1798518326,1,200,85,'');
INSERT INTO uptime VALUES(1,1798518626,1,200,86,'');
INSERT INTO uptime VALUES(1,1798518926,1,200,87,'');
INSERT INTO uptime VALUES(1,1798519226,1,200,88,'');
INSERT INTO uptime VALUES(1,1798519526,1,200,89,'');
INSERT INTO uptime VALUES(1,1798519826,1,200,90,'');
INSERT INTO uptime VALUES(1,1798520126,1,200,91,'');
INSERT INTO uptime VALUES(1,1798520426,1,200,92,'');
INSERT INTO uptime VALUES(1,1798520726,1,200,93,'');
INSERT INTO uptime VALUES(1,1798521026,1,200,94,'');
INSERT INTO uptime VALUES(1,1798521326,1,200,95,'');
INSERT INTO uptime VALUES(1,1798521626,1,200,96,'');
INSERT INTO uptime VALUES(1,1798521926,1,200,97,'');
INSERT INTO uptime VALUES(1,1798522226,1,200,98,'');
INSERT INTO uptime VALUES(1,1798522526,1,200,99,'');
INSERT INTO uptime VALUES(1,1798522826,1,200,100,'');
INSERT INTO uptime VALUES(1,1798523126,1,200,101,'');
INSERT INTO uptime VALUES(1,1798523426,1,200,102,'');
INSERT INTO uptime VALUES(1,1798523726,1,200,103,'');
INSERT INTO uptime VALUES(1,1798524026,1,200,104,'');
INSERT INTO uptime VALUES(1,1798524326,1,200,105,'');
INSERT INTO uptime VALUES(1,1798524626,1,200,106,'');
INSERT INTO uptime VALUES(1,1798524926,1,200,107,'');
INSERT INTO uptime VALUES(1,1798525226,1,200,108,'');
INSERT INTO uptime VALUES(1,1798525526,1,200,109,'');
INSERT INTO uptime VALUES(1,1798525826,1,200,110,'');
INSERT INTO uptime VALUES(1,1798526126,1,200,111,'');
INSERT INTO uptime VALUES(1,1798526426,1,200,112,'');
INSERT INTO uptime VALUES(1,1798526726,1,200,113,'');
INSERT INTO uptime VALUES(1,1798527026,1,200,114,'');
INSERT INTO uptime VALUES(1,1798527326,1,200,115,'');
INSERT INTO uptime VALUES(1,1798527626,1,200,116,'');
INSERT INTO uptime VALUES(1,1798527926,1,200,117,'');
INSERT INTO uptime VALUES(1,1798528226,1,200,118,'');
INSERT INTO uptime VALUES(1,1798528526,1,200,119,'');
INSERT INTO uptime VALUES(1,1798528826,1,200,80,'');
INSERT INTO uptime VALUES(1,1798529126,1,200,81,'');
INSERT INTO uptime VALUES(1,1798529426,1,200,82,'');
INSERT INTO uptime VALUES(1,1798529726,1,200,83,'');
INSERT INTO uptime VALUES(1,1798530026,1,200,84,'');
INSERT INTO uptime VALUES(1,1798530326,1,200,85,'');
INSERT INTO uptime VALUES(1,1798530626,1,200,86,'');
INSERT INTO uptime VALUES(1,1798530926,1,200,87,'');
INSERT INTO uptime VALUES(1,1798531226,1,200,88,'');
INSERT INTO uptime VALUES(1,1798531526,1,200,89,'');
INSERT INTO uptime VALUES(1,1798531826,1,200,90,'');
INSERT INTO uptime VALUES(1,1798532126,1,200,91,'');
INSERT INTO uptime VALUES(1,1798532426,1,200,92,'');
INSERT INTO uptime VALUES(1,1798532726,1,200,93,'');
INSERT INTO uptime VALUES(1,1798533026,1,200,94,'');
INSERT INTO uptime VALUES(1,1798533326,1,200,95,'');
INSERT INTO uptime VALUES(3,1798360826,1,200,80,'');
INSERT INTO uptime VALUES(3,1798361726,1,200,83,'');
INSERT INTO uptime VALUES(3,1798362626,1,200,86,'');
INSERT INTO uptime VALUES(3,1798363526,1,200,89,'');
INSERT INTO uptime VALUES(3,1798364426,1,200,92,'');
INSERT INTO uptime VALUES(3,1798365326,1,200,95,'');
INSERT INTO uptime VALUES(3,1798366226,1,200,98,'');
INSERT INTO uptime VALUES(3,1798367126,1,200,101,'');
INSERT INTO uptime VALUES(3,1798368026,1,200,104,'');
INSERT INTO uptime VALUES(3,1798368926,1,200,107,'');
INSERT INTO uptime VALUES(3,1798369826,1,200,110,'');
INSERT INTO uptime VALUES(3,1798370726,1,200,113,'');
INSERT INTO uptime VALUES(3,1798371626,1,200,116,'');
INSERT INTO uptime VALUES(3,1798372526,1,200,119,'');
INSERT INTO uptime VALUES(3,1798373426,1,200,82,'');
INSERT INTO uptime VALUES(3,1798374326,1,200,85,'');
INSERT INTO uptime VALUES(3,1798375226,1,200,88,'');
INSERT INTO uptime VALUES(3,1798376126,1,200,91,'');
INSERT INTO uptime VALUES(3,1798377026,1,200,94,'');
INSERT INTO uptime VALUES(3,1798377926,1,200,97,'');
INSERT INTO uptime VALUES(3,1798378826,1,200,100,'');
INSERT INTO uptime VALUES(3,1798379726,1,200,103,'');
INSERT INTO uptime VALUES(3,1798380626,1,200,106,'');
INSERT INTO uptime VALUES(3,1798381526,1,200,109,'');
INSERT INTO uptime VALUES(3,1798382426,1,200,112,'');
INSERT INTO uptime VALUES(3,1798383326,1,200,115,'');
INSERT INTO uptime VALUES(3,1798384226,1,200,118,'');
INSERT INTO uptime VALUES(3,1798385126,1,200,81,'');
INSERT INTO uptime VALUES(3,1798386026,1,200,84,'');
INSERT INTO uptime VALUES(3,1798386926,1,200,87,'');
INSERT INTO uptime VALUES(3,1798387826,1,200,90,'');
INSERT INTO uptime VALUES(3,1798388726,1,200,93,'');
INSERT INTO uptime VALUES(3,1798389626,1,200,96,'');
INSERT INTO uptime VALUES(3,1798390526,1,200,99,'');
INSERT INTO uptime VALUES(3,1798391426,1,200,102,'');
INSERT INTO uptime VALUES(3,1798392326,1,200,105,'');
INSERT INTO uptime VALUES(3,1798393226,1,200,108,'');
INSERT INTO uptime VALUES(3,1798394126,1,200,111,'');
INSERT INTO uptime VALUES(3,1798395026,1,200,114,'');
INSERT INTO uptime VALUES(3,1798395926,1,200,117,'');
INSERT INTO uptime VALUES(3,1798396826,1,200,80,'');
INSERT INTO uptime VALUES(3,1798397726,1,200,83,'');
INSERT INTO uptime VALUES(3,1798398626,1,200,86,'');
INSERT INTO uptime VALUES(3,1798399526,1,200,89,'');
INSERT INTO uptime VALUES(3,1798400426,1,200,92,'');
INSERT INTO uptime VALUES(3,1798401326,1,200,95,'');
INSERT INTO uptime VALUES(3,1798402226,1,200,98,'');
INSERT INTO uptime VALUES(3,1798403126,1,200,101,'');
INSERT INTO uptime VALUES(3,1798404026,1,200,104,'');
INSERT INTO uptime VALUES(3,1798404926,1,200,107,'');
INSERT INTO uptime VALUES(3,1798405826,1,200,110,'');
INSERT INTO uptime VALUES(3,1798406726,1,200,113,'');
INSERT INTO uptime VALUES(3,1798407626,1,200,116,'');
INSERT INTO uptime VALUES(3,1798408526,1,200,119,'');
INSERT INTO uptime VALUES(3,1798409426,1,200,82,'');
INSERT INTO uptime VALUES(3,1798410326,1,200,85,'');
INSERT INTO uptime VALUES(3,1798411226,1,200,88,'');
INSERT INTO uptime VALUES(3,1798412126,1,200,91,'');
INSERT INTO uptime VALUES(3,1798413026,1,200,94,'');
INSERT INTO uptime VALUES(3,1798413926,1,200,97,'');
INSERT INTO uptime VALUES(3,1798414826,1,200,100,'');
INSERT INTO uptime VALUES(3,1798415726,1,200,103,'');
INSERT INTO uptime VALUES(3,1798416626,1,200,106,'');
INSERT INTO uptime VALUES(3,1798417526,1,200,109,'');
INSERT INTO uptime VALUES(3,1798418426,1,200,112,'');
INSERT INTO uptime VALUES(3,1798419326,1,200,115,'');
INSERT INTO uptime VALUES(3,1798420226,1,200,118,'');
INSERT INTO uptime VALUES(3,1798421126,1,200,81,'');
INSERT INTO uptime VALUES(3,1798422026,1,200,84,'');
INSERT INTO uptime VALUES(3,1798422926,1,200,87,'');
INSERT INTO uptime VALUES(3,1798423826,1,200,90,'');
INSERT INTO uptime VALUES(3,1798424726,1,200,93,'');
INSERT INTO uptime VALUES(3,1798425626,1,200,96,'');
INSERT INTO uptime VALUES(3,1798426526,1,200,99,'');
INSERT INTO uptime VALUES(3,1798427426,1,200,102,'');
INSERT INTO uptime VALUES(3,1798428326,1,200,105,'');
INSERT INTO uptime VALUES(3,1798429226,1,200,108,'');
INSERT INTO uptime VALUES(3,1798430126,1,200,111,'');
INSERT INTO uptime VALUES(3,1798431026,1,200,114,'');
INSERT INTO uptime VALUES(3,1798431926,1,200,117,'');
INSERT INTO uptime VALUES(3,1798432826,1,200,80,'');
INSERT INTO uptime VALUES(3,1798433726,1,200,83,'');
INSERT INTO uptime VALUES(3,1798434626,1,200,86,'');
INSERT INTO uptime VALUES(3,1798435526,1,200,89,'');
INSERT INTO uptime VALUES(3,1798436426,1,200,92,'');
INSERT INTO uptime VALUES(3,1798437326,1,200,95,'');
INSERT INTO uptime VALUES(3,1798438226,1,200,98,'');
INSERT INTO uptime VALUES(3,1798439126,1,200,101,'');
INSERT INTO uptime VALUES(3,1798440026,1,200,104,'');
INSERT INTO uptime VALUES(3,1798440926,1,200,107,'');
INSERT INTO uptime VALUES(3,1798441826,1,200,110,'');
INSERT INTO uptime VALUES(3,1798442726,1,200,113,'');
INSERT INTO uptime VALUES(3,1798443626,1,200,116,'');
INSERT INTO uptime VALUES(3,1798444526,1,200,119,'');
INSERT INTO uptime VALUES(3,1798445426,1,200,82,'');
INSERT INTO uptime VALUES(3,1798446326,1,200,85,'');
INSERT INTO uptime VALUES(3,1798447226,1,200,88,'');
INSERT INTO uptime VALUES(3,1798448126,1,200,91,'');
INSERT INTO uptime VALUES(3,1798449026,1,200,94,'');
INSERT INTO uptime VALUES(3,1798449926,1,200,97,'');
INSERT INTO uptime VALUES(3,1798450826,1,200,100,'');
INSERT INTO uptime VALUES(3,1798451726,1,200,103,'');
INSERT INTO uptime VALUES(3,1798452626,1,200,106,'');
INSERT INTO uptime VALUES(3,1798453526,1,200,109,'');
INSERT INTO uptime VALUES(3,1798454426,1,200,112,'');
INSERT INTO uptime VALUES(3,1798455326,1,200,115,'');
INSERT INTO uptime VALUES(3,1798456226,1,200,118,'');
INSERT INTO uptime VALUES(3,1798457126,1,200,81,'');
INSERT INTO uptime VALUES(3,1798458026,1,200,84,'');
INSERT INTO uptime VALUES(3,1798458926,1,200,87,'');
INSERT INTO uptime VALUES(3,1798459826,1,200,90,'');
INSERT INTO uptime VALUES(3,1798460726,1,200,93,'');
INSERT INTO uptime VALUES(3,1798461626,1,200,96,'');
INSERT INTO uptime VALUES(3,1798462526,1,200,99,'');
INSERT INTO uptime VALUES(3,1798463426,1,200,102,'');
INSERT INTO uptime VALUES(3,1798464326,1,200,105,'');
INSERT INTO uptime VALUES(3,1798465226,1,200,108,'');
INSERT INTO uptime VALUES(3,1798466126,1,200,111,'');
INSERT INTO uptime VALUES(3,1798467026,1,200,114,'');
INSERT INTO uptime VALUES(3,1798467926,1,200,117,'');
INSERT INTO uptime VALUES(3,1798468826,1,200,80,'');
INSERT INTO uptime VALUES(3,1798469726,1,200,83,'');
INSERT INTO uptime VALUES(3,1798470626,1,200,86,'');
INSERT INTO uptime VALUES(3,1798471526,1,200,89,'');
INSERT INTO uptime VALUES(3,1798472426,1,200,92,'');
INSERT INTO uptime VALUES(3,1798473326,1,200,95,'');
INSERT INTO uptime VALUES(3,1798474226,1,200,98,'');
INSERT INTO uptime VALUES(3,1798475126,1,200,101,'');
INSERT INTO uptime VALUES(3,1798476026,1,200,104,'');
INSERT INTO uptime VALUES(3,1798476926,1,200,107,'');
INSERT INTO uptime VALUES(3,1798477826,1,200,110,'');
INSERT INTO uptime VALUES(3,1798478726,1,200,113,'');
INSERT INTO uptime VALUES(3,1798479626,1,200,116,'');
INSERT INTO uptime VALUES(3,1798480526,1,200,119,'');
INSERT INTO uptime VALUES(3,1798481426,1,200,82,'');
INSERT INTO uptime VALUES(3,1798482326,1,200,85,'');
INSERT INTO uptime VALUES(3,1798483226,1,200,88,'');
INSERT INTO uptime VALUES(3,1798484126,1,200,91,'');
INSERT INTO uptime VALUES(3,1798485026,1,200,94,'');
INSERT INTO uptime VALUES(3,1798485926,1,200,97,'');
INSERT INTO uptime VALUES(3,1798486826,1,200,100,'');
INSERT INTO uptime VALUES(3,1798487726,1,200,103,'');
INSERT INTO uptime VALUES(3,1798488626,1,200,106,'');
INSERT INTO uptime VALUES(3,1798489526,1,200,109,'');
INSERT INTO uptime VALUES(3,1798490426,1,200,112,'');
INSERT INTO uptime VALUES(3,1798491326,1,200,115,'');
INSERT INTO uptime VALUES(3,1798492226,1,200,118,'');
INSERT INTO uptime VALUES(3,1798493126,1,200,81,'');
INSERT INTO uptime VALUES(3,1798494026,1,200,84,'');
INSERT INTO uptime VALUES(3,1798494926,1,200,87,'');
INSERT INTO uptime VALUES(3,1798495826,1,200,90,'');
INSERT INTO uptime VALUES(3,1798496726,1,200,93,'');
INSERT INTO uptime VALUES(3,1798497626,1,200,96,'');
INSERT INTO uptime VALUES(3,1798498526,1,200,99,'');
INSERT INTO uptime VALUES(3,1798499426,1,200,102,'');
INSERT INTO uptime VALUES(3,1798500326,1,200,105,'');
INSERT INTO uptime VALUES(3,1798501226,1,200,108,'');
INSERT INTO uptime VALUES(3,1798502126,1,200,111,'');
INSERT INTO uptime VALUES(3,1798503026,1,200,114,'');
INSERT INTO uptime VALUES(3,1798503926,1,200,117,'');
INSERT INTO uptime VALUES(3,1798504826,1,200,80,'');
INSERT INTO uptime VALUES(3,1798505726,1,200,83,'');
INSERT INTO uptime VALUES(3,1798506626,1,200,86,'');
INSERT INTO uptime VALUES(3,1798507526,1,200,89,'');
INSERT INTO uptime VALUES(3,1798508426,1,200,92,'');
INSERT INTO uptime VALUES(3,1798509326,1,200,95,'');
INSERT INTO uptime VALUES(3,1798510226,1,200,98,'');
INSERT INTO uptime VALUES(3,1798511126,1,200,101,'');
INSERT INTO uptime VALUES(3,1798512026,1,200,104,'');
INSERT INTO uptime VALUES(3,1798512926,1,200,107,'');
INSERT INTO uptime VALUES(3,1798513826,1,200,110,'');
INSERT INTO uptime VALUES(3,1798514726,1,200,113,'');
INSERT INTO uptime VALUES(3,1798515626,1,200,116,'');
INSERT INTO uptime VALUES(3,1798516526,1,200,119,'');
INSERT INTO uptime VALUES(3,1798517426,1,200,82,'');
INSERT INTO uptime VALUES(3,1798518326,1,200,85,'');
INSERT INTO uptime VALUES(3,1798519226,1,200,88,'');
INSERT INTO uptime VALUES(3,1798520126,1,200,91,'');
INSERT INTO uptime VALUES(3,1798521026,1,200,94,'');
INSERT INTO uptime VALUES(3,1798521926,1,200,97,'');
INSERT INTO uptime VALUES(3,1798522826,1,200,100,'');
INSERT INTO uptime VALUES(3,1798523726,1,200,103,'');
INSERT INTO uptime VALUES(3,1798524626,1,200,106,'');
INSERT INTO uptime VALUES(3,1798525526,1,200,109,'');
INSERT INTO uptime VALUES(3,1798526426,1,200,112,'');
INSERT INTO uptime VALUES(3,1798527326,1,200,115,'');
INSERT INTO uptime VALUES(3,1798528226,1,200,118,'');
INSERT INTO uptime VALUES(3,1798529126,1,200,81,'');
INSERT INTO uptime VALUES(3,1798530026,1,200,84,'');
INSERT INTO uptime VALUES(3,1798530926,1,200,87,'');
INSERT INTO uptime VALUES(3,1798531826,1,200,90,'');
INSERT INTO uptime VALUES(3,1798532726,1,200,93,'');
INSERT INTO uptime VALUES(4,1798360826,1,200,80,'');
INSERT INTO uptime VALUES(4,1798361726,1,200,83,'');
INSERT INTO uptime VALUES(4,1798362626,1,200,86,'');
INSERT INTO uptime VALUES(4,1798363526,1,200,89,'');
INSERT INTO uptime VALUES(4,1798364426,1,200,92,'');
INSERT INTO uptime VALUES(4,1798365326,1,200,95,'');
INSERT INTO uptime VALUES(4,1798366226,1,200,98,'');
INSERT INTO uptime VALUES(4,1798367126,1,200,101,'');
INSERT INTO uptime VALUES(4,1798368026,1,200,104,'');
INSERT INTO uptime VALUES(4,1798368926,1,200,107,'');
INSERT INTO uptime VALUES(4,1798369826,1,200,110,'');
INSERT INTO uptime VALUES(4,1798370726,1,200,113,'');
INSERT INTO uptime VALUES(4,1798371626,1,200,116,'');
INSERT INTO uptime VALUES(4,1798372526,1,200,119,'');
INSERT INTO uptime VALUES(4,1798373426,1,200,82,'');
INSERT INTO uptime VALUES(4,1798374326,1,200,85,'');
INSERT INTO uptime VALUES(4,1798375226,1,200,88,'');
INSERT INTO uptime VALUES(4,1798376126,1,200,91,'');
INSERT INTO uptime VALUES(4,1798377026,1,200,94,'');
INSERT INTO uptime VALUES(4,1798377926,1,200,97,'');
INSERT INTO uptime VALUES(4,1798378826,1,200,100,'');
INSERT INTO uptime VALUES(4,1798379726,1,200,103,'');
INSERT INTO uptime VALUES(4,1798380626,1,200,106,'');
INSERT INTO uptime VALUES(4,1798381526,1,200,109,'');
INSERT INTO uptime VALUES(4,1798382426,1,200,112,'');
INSERT INTO uptime VALUES(4,1798383326,1,200,115,'');
INSERT INTO uptime VALUES(4,1798384226,1,200,118,'');
INSERT INTO uptime VALUES(4,1798385126,1,200,81,'');
INSERT INTO uptime VALUES(4,1798386026,1,200,84,'');
INSERT INTO uptime VALUES(4,1798386926,1,200,87,'');
INSERT INTO uptime VALUES(4,1798387826,1,200,90,'');
INSERT INTO uptime VALUES(4,1798388726,1,200,93,'');
INSERT INTO uptime VALUES(4,1798389626,1,200,96,'');
INSERT INTO uptime VALUES(4,1798390526,1,200,99,'');
INSERT INTO uptime VALUES(4,1798391426,1,200,102,'');
INSERT INTO uptime VALUES(4,1798392326,1,200,105,'');
INSERT INTO uptime VALUES(4,1798393226,1,200,108,'');
INSERT INTO uptime VALUES(4,1798394126,1,200,111,'');
INSERT INTO uptime VALUES(4,1798395026,1,200,114,'');
INSERT INTO uptime VALUES(4,1798395926,1,200,117,'');
INSERT INTO uptime VALUES(4,1798396826,1,200,80,'');
INSERT INTO uptime VALUES(4,1798397726,1,200,83,'');
INSERT INTO uptime VALUES(4,1798398626,1,200,86,'');
INSERT INTO uptime VALUES(4,1798399526,1,200,89,'');
INSERT INTO uptime VALUES(4,1798400426,1,200,92,'');
INSERT INTO uptime VALUES(4,1798401326,1,200,95,'');
INSERT INTO uptime VALUES(4,1798402226,1,200,98,'');
INSERT INTO uptime VALUES(4,1798403126,1,200,101,'');
INSERT INTO uptime VALUES(4,1798404026,1,200,104,'');
INSERT INTO uptime VALUES(4,1798404926,1,200,107,'');
INSERT INTO uptime VALUES(4,1798405826,1,200,110,'');
INSERT INTO uptime VALUES(4,1798406726,1,200,113,'');
INSERT INTO uptime VALUES(4,1798407626,1,200,116,'');
INSERT INTO uptime VALUES(4,1798408526,1,200,119,'');
INSERT INTO uptime VALUES(4,1798409426,1,200,82,'');
INSERT INTO uptime VALUES(4,1798410326,1,200,85,'');
INSERT INTO uptime VALUES(4,1798411226,1,200,88,'');
INSERT INTO uptime VALUES(4,1798412126,1,200,91,'');
INSERT INTO uptime VALUES(4,1798413026,1,200,94,'');
INSERT INTO uptime VALUES(4,1798413926,1,200,97,'');
INSERT INTO uptime VALUES(4,1798414826,1,200,100,'');
INSERT INTO uptime VALUES(4,1798415726,1,200,103,'');
INSERT INTO uptime VALUES(4,1798416626,1,200,106,'');
INSERT INTO uptime VALUES(4,1798417526,1,200,109,'');
INSERT INTO uptime VALUES(4,1798418426,1,200,112,'');
INSERT INTO uptime VALUES(4,1798419326,1,200,115,'');
INSERT INTO uptime VALUES(4,1798420226,1,200,118,'');
INSERT INTO uptime VALUES(4,1798421126,1,200,81,'');
INSERT INTO uptime VALUES(4,1798422026,1,200,84,'');
INSERT INTO uptime VALUES(4,1798422926,1,200,87,'');
INSERT INTO uptime VALUES(4,1798423826,1,200,90,'');
INSERT INTO uptime VALUES(4,1798424726,1,200,93,'');
INSERT INTO uptime VALUES(4,1798425626,1,200,96,'');
INSERT INTO uptime VALUES(4,1798426526,1,200,99,'');
INSERT INTO uptime VALUES(4,1798427426,1,200,102,'');
INSERT INTO uptime VALUES(4,1798428326,1,200,105,'');
INSERT INTO uptime VALUES(4,1798429226,1,200,108,'');
INSERT INTO uptime VALUES(4,1798430126,1,200,111,'');
INSERT INTO uptime VALUES(4,1798431026,1,200,114,'');
INSERT INTO uptime VALUES(4,1798431926,1,200,117,'');
INSERT INTO uptime VALUES(4,1798432826,1,200,80,'');
INSERT INTO uptime VALUES(4,1798433726,1,200,83,'');
INSERT INTO uptime VALUES(4,1798434626,1,200,86,'');
INSERT INTO uptime VALUES(4,1798435526,1,200,89,'');
INSERT INTO uptime VALUES(4,1798436426,1,200,92,'');
INSERT INTO uptime VALUES(4,1798437326,1,200,95,'');
INSERT INTO uptime VALUES(4,1798438226,1,200,98,'');
INSERT INTO uptime VALUES(4,1798439126,1,200,101,'');
INSERT INTO uptime VALUES(4,1798440026,1,200,104,'');
INSERT INTO uptime VALUES(4,1798440926,1,200,107,'');
INSERT INTO uptime VALUES(4,1798441826,1,200,110,'');
INSERT INTO uptime VALUES(4,1798442726,1,200,113,'');
INSERT INTO uptime VALUES(4,1798443626,1,200,116,'');
INSERT INTO uptime VALUES(4,1798444526,1,200,119,'');
INSERT INTO uptime VALUES(4,1798445426,1,200,82,'');
INSERT INTO uptime VALUES(4,1798446326,1,200,85,'');
INSERT INTO uptime VALUES(4,1798447226,1,200,88,'');
INSERT INTO uptime VALUES(4,1798448126,1,200,91,'');
INSERT INTO uptime VALUES(4,1798449026,1,200,94,'');
INSERT INTO uptime VALUES(4,1798449926,1,200,97,'');
INSERT INTO uptime VALUES(4,1798450826,1,200,100,'');
INSERT INTO uptime VALUES(4,1798451726,1,200,103,'');
INSERT INTO uptime VALUES(4,1798452626,1,200,106,'');
INSERT INTO uptime VALUES(4,1798453526,1,200,109,'');
INSERT INTO uptime VALUES(4,1798454426,1,200,112,'');
INSERT INTO uptime VALUES(4,1798455326,1,200,115,'');
INSERT INTO uptime VALUES(4,1798456226,1,200,118,'');
INSERT INTO uptime VALUES(4,1798457126,1,200,81,'');
INSERT INTO uptime VALUES(4,1798458026,1,200,84,'');
INSERT INTO uptime VALUES(4,1798458926,1,200,87,'');
INSERT INTO uptime VALUES(4,1798459826,1,200,90,'');
INSERT INTO uptime VALUES(4,1798460726,1,200,93,'');
INSERT INTO uptime VALUES(4,1798461626,1,200,96,'');
INSERT INTO uptime VALUES(4,1798462526,1,200,99,'');
INSERT INTO uptime VALUES(4,1798463426,1,200,102,'');
INSERT INTO uptime VALUES(4,1798464326,1,200,105,'');
INSERT INTO uptime VALUES(4,1798465226,1,200,108,'');
INSERT INTO uptime VALUES(4,1798466126,1,200,111,'');
INSERT INTO uptime VALUES(4,1798467026,1,200,114,'');
INSERT INTO uptime VALUES(4,1798467926,1,200,117,'');
INSERT INTO uptime VALUES(4,1798468826,1,200,80,'');
INSERT INTO uptime VALUES(4,1798469726,1,200,83,'');
INSERT INTO uptime VALUES(4,1798470626,1,200,86,'');
INSERT INTO uptime VALUES(4,1798471526,1,200,89,'');
INSERT INTO uptime VALUES(4,1798472426,1,200,92,'');
INSERT INTO uptime VALUES(4,1798473326,1,200,95,'');
INSERT INTO uptime VALUES(4,1798474226,1,200,98,'');
INSERT INTO uptime VALUES(4,1798475126,1,200,101,'');
INSERT INTO uptime VALUES(4,1798476026,1,200,104,'');
INSERT INTO uptime VALUES(4,1798476926,1,200,107,'');
INSERT INTO uptime VALUES(4,1798477826,1,200,110,'');
INSERT INTO uptime VALUES(4,1798478726,1,200,113,'');
INSERT INTO uptime VALUES(4,1798479626,1,200,116,'');
INSERT INTO uptime VALUES(4,1798480526,1,200,119,'');
INSERT INTO uptime VALUES(4,1798481426,1,200,82,'');
INSERT INTO uptime VALUES(4,1798482326,1,200,85,'');
INSERT INTO uptime VALUES(4,1798483226,1,200,88,'');
INSERT INTO uptime VALUES(4,1798484126,1,200,91,'');
INSERT INTO uptime VALUES(4,1798485026,1,200,94,'');
INSERT INTO uptime VALUES(4,1798485926,1,200,97,'');
INSERT INTO uptime VALUES(4,1798486826,1,200,100,'');
INSERT INTO uptime VALUES(4,1798487726,1,200,103,'');
INSERT INTO uptime VALUES(4,1798488626,1,200,106,'');
INSERT INTO uptime VALUES(4,1798489526,1,200,109,'');
INSERT INTO uptime VALUES(4,1798490426,1,200,112,'');
INSERT INTO uptime VALUES(4,1798491326,1,200,115,'');
INSERT INTO uptime VALUES(4,1798492226,1,200,118,'');
INSERT INTO uptime VALUES(4,1798493126,1,200,81,'');
INSERT INTO uptime VALUES(4,1798494026,1,200,84,'');
INSERT INTO uptime VALUES(4,1798494926,1,200,87,'');
INSERT INTO uptime VALUES(4,1798495826,1,200,90,'');
INSERT INTO uptime VALUES(4,1798496726,1,200,93,'');
INSERT INTO uptime VALUES(4,1798497626,1,200,96,'');
INSERT INTO uptime VALUES(4,1798498526,1,200,99,'');
INSERT INTO uptime VALUES(4,1798499426,1,200,102,'');
INSERT INTO uptime VALUES(4,1798500326,1,200,105,'');
INSERT INTO uptime VALUES(4,1798501226,1,200,108,'');
INSERT INTO uptime VALUES(4,1798502126,1,200,111,'');
INSERT INTO uptime VALUES(4,1798503026,1,200,114,'');
INSERT INTO uptime VALUES(4,1798503926,1,200,117,'');
INSERT INTO uptime VALUES(4,1798504826,1,200,80,'');
INSERT INTO uptime VALUES(4,1798505726,1,200,83,'');
INSERT INTO uptime VALUES(4,1798506626,1,200,86,'');
INSERT INTO uptime VALUES(4,1798507526,1,200,89,'');
INSERT INTO uptime VALUES(4,1798508426,1,200,92,'');
INSERT INTO uptime VALUES(4,1798509326,1,200,95,'');
INSERT INTO uptime VALUES(4,1798510226,1,200,98,'');
INSERT INTO uptime VALUES(4,1798511126,1,200,101,'');
INSERT INTO uptime VALUES(4,1798512026,1,200,104,'');
INSERT INTO uptime VALUES(4,1798512926,1,200,107,'');
INSERT INTO uptime VALUES(4,1798513826,1,200,110,'');
INSERT INTO uptime VALUES(4,1798514726,1,200,113,'');
INSERT INTO uptime VALUES(4,1798515626,1,200,116,'');
INSERT INTO uptime VALUES(4,1798516526,1,200,119,'');
INSERT INTO uptime VALUES(4,1798517426,1,200,82,'');
INSERT INTO uptime VALUES(4,1798518326,1,200,85,'');
INSERT INTO uptime VALUES(4,1798519226,1,200,88,'');
INSERT INTO uptime VALUES(4,1798520126,1,200,91,'');
INSERT INTO uptime VALUES(4,1798521026,1,200,94,'');
INSERT INTO uptime VALUES(4,1798521926,1,200,97,'');
INSERT INTO uptime VALUES(4,1798522826,1,200,100,'');
INSERT INTO uptime VALUES(4,1798523726,1,200,103,'');
INSERT INTO uptime VALUES(4,1798524626,1,200,106,'');
INSERT INTO uptime VALUES(4,1798525526,1,200,109,'');
INSERT INTO uptime VALUES(4,1798526426,1,200,112,'');
INSERT INTO uptime VALUES(4,1798527326,1,200,115,'');
INSERT INTO uptime VALUES(4,1798528226,1,200,118,'');
INSERT INTO uptime VALUES(4,1798529126,0,503,81,'The home page answered 503.');
INSERT INTO uptime VALUES(4,1798530026,0,503,84,'The home page answered 503.');
INSERT INTO uptime VALUES(4,1798530926,0,503,87,'The home page answered 503.');
INSERT INTO uptime VALUES(4,1798531826,0,503,90,'The home page answered 503.');
INSERT INTO uptime VALUES(4,1798532726,0,503,93,'The home page answered 503.');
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
INSERT INTO monitors VALUES(1,1799311226,'corner-bakery.example',1815813626,'',1798533617,'{"at":1798533626,"cls":"0.01","lcp":"1.9 s","score":91,"tbt":"40 ms"}',1798533626);
INSERT INTO monitors VALUES(2,NULL,NULL,NULL,'A local address: there''s no domain to renew and PageSpeed can''t reach it.',1798533619,NULL,NULL);
INSERT INTO monitors VALUES(3,NULL,NULL,NULL,'A local address: there''s no domain to renew and PageSpeed can''t reach it.',1798533621,NULL,NULL);
INSERT INTO monitors VALUES(4,NULL,NULL,NULL,'A local address: there''s no domain to renew and PageSpeed can''t reach it.',1798533623,NULL,NULL);
CREATE TABLE clients (
    id       INTEGER PRIMARY KEY,
    name     TEXT NOT NULL UNIQUE COLLATE NOCASE,
    email    TEXT NOT NULL DEFAULT '',
    notes    TEXT NOT NULL DEFAULT '',
    added_at INTEGER NOT NULL DEFAULT (unixepoch())
) STRICT;
INSERT INTO clients VALUES(1,'Corner Bakery Ltd','ana@example.com','Pays yearly.',1798533615);
INSERT INTO clients VALUES(2,'Bo''s Bikes','','Pays yearly.',1798533615);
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
