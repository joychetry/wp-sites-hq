-- SPDX-License-Identifier: GPL-3.0-or-later
-- A data folder WP Sites HQ 0.7.0 filled itself; see README.md. Every name, address and token in it is made up.
PRAGMA foreign_keys=OFF;
BEGIN TRANSACTION;
CREATE TABLE credentials (
    name       TEXT PRIMARY KEY NOT NULL,
    blob       BLOB NOT NULL,
    updated_at INTEGER NOT NULL DEFAULT (unixepoch())
) STRICT;
INSERT INTO credentials VALUES('site:1',x'18d15cb2999addd7ca5f5faee2e04e37e504cff7d93120e36b25155e396abd86fb997f02c3841ccab1cccebc1f3a6d1451b607ccb534f81309feab1afb1896660c186c425ad86e04766bfdd10e17ed7d5719162c19005f837f7ae9414b2d64d300aa3c48fe32a795240bdd3023ecc3f503dc7b412337c7e702838ebd07e6be004831f2eb45ea20',1798533590);
INSERT INTO credentials VALUES('site:2',x'97fc97e8ec63b38fb68a9028256de32630cb1e01fcbf74a24bdc39d56a89b7a252c0ac607150d27cd332a05a4b80e440ca76c393f04935e853fc45a3be2ea82ba8445ddca8431228cde8e8a909ef976e537a9bb828d8a764cf3b037c952b223dccdf77dd48228e5659a0954868b7430e735b885d56eb145f53c31a72aa7f2381489ce5b895ce16',1798533590);
INSERT INTO credentials VALUES('site:2:folder',x'15f425b91693a605c374c00b2d2b383d91c16a1840c4c0c7af1aad8562af306a0beca9dd19d980282956294131eef0dc4c1ceb9446deae5b93eaaae98a7cef8ad744346b6d1adac92deebe1654053d7f0f6b26faf564a81bf29f',1798533579);
INSERT INTO credentials VALUES('site:3',x'fa3ca9f959cba4114496456a402e04f1e3c25741344d86d29343f75720c68cabd36acc4cf500c3f4285b52f012c4cb602f14841722dea7369165ebfe69f3cc286e9315c06d90eaae7cf8f84848849ee4501cdb16545168553b90a74dcdd09794aa1c52d87f0a08',1798533579);
INSERT INTO credentials VALUES('site:4',x'5ce68b550e2d598c768aec46183296bea07f6777d20d7116bc34115db66f012da5d4222a8dc7c2aaa0fc23c5bc1be66e29901035478741d7dd8329adc77888c32b53b7b48596abbfe2a8e5b0340591201069eb52de034e227ed8d8e44e62ae2360e3e9d5ca02c02e8b7d9f566e951ba734477296018be50bafb2f7298cb52c256036daef6b8ffa',1798533590);
INSERT INTO credentials VALUES('site:1:agent',x'404bfb1118f3fec5e463fe1e277738aedb7cbb9cf75eb237cf075d78733b13d0af9cbaaa0acd0fe24a2962513673324a7ae9590e81cb0613a8be739706c1c550fe7f6f2868c9b9c5c5b01e6d6c466b3d3ffd154a6e7241d6027768e7f0ddd5cb4a4bd537d1c6d4fce38f4dec234e4de5a51c25a9c65697afe31161834d9e31acd221e63d901331c6263a563ae679afbb7b8bbe',1798533590);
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
INSERT INTO sites VALUES(1,'http://127.0.0.1:10001','Test Site','classic_monks','http://127.0.0.1:10001/wp-json/classic-monks/v1/mcp','{"issuer":"http://127.0.0.1:10001","token_endpoint":"http://127.0.0.1:10001/wp-json/classic-monks/v1/oauth/token","revocation_endpoint":"http://127.0.0.1:10001/wp-json/classic-monks/v1/oauth/revoke","client_id":"cmc_test_1"}',NULL,'7.1.3','8.4.26','2.6.0-dev','{"abilities":["get-posts","update-post","get-site-snapshot","list-plugin-versions","update-plugin","rollback-plugin","activate-plugin","deactivate-plugin","uninstall-plugin","set-plugin-auto-update","install-plugin","install-zip","get-http-status","get-error-log-since","verify-core-checksums","verify-plugin-checksums","list-post-types","get-post-by-id","get-terms","get-media","create-post","delete-post","import-media-from-url","get-post-meta","list-revisions","restore-revision","untrash-post","upload-media","update-media","replace-media","restore-replaced-media","trash-media","restore-media","get-acf-fields","update-acf-fields","get-users","create-user","update-user","delete-user","send-password-reset","get-comments","moderate-comment","reply-to-comment","create-login-link","get-features","update-features","get-settings-schema","get-settings","update-settings","list-ai-activity","undo-operation","list-pending-approvals","get-404-report","get-search-report","get-unused-media-report","get-login-security-report","get-2fa-report","list-products","get-store-overview","update-products","get-hq-status"],"approvals":true,"connector":{"hosts":[{"connector":"1.1.0","name":"Classic Monks Pro","version":"2.6.0-dev"},{"connector":"1.1.0","name":"WP Sites HQ","version":"1.0.0"}],"version":"1.1.0"},"degraded":false,"environment":"local","hq_status":true,"modules":{"ai":true,"bricks":false,"woocommerce":true},"operator":true,"pending_approvals":0,"plugin":{"name":"Classic Monks Pro","version":"2.6.0-dev"},"read_only":["get-posts","get-site-snapshot","list-plugin-versions","get-http-status","get-error-log-since","verify-core-checksums","verify-plugin-checksums","list-post-types","get-post-by-id","get-terms","get-media","get-post-meta","list-revisions","get-acf-fields","get-users","get-comments","get-features","get-settings-schema","get-settings","list-ai-activity","list-pending-approvals","get-404-report","get-search-report","get-unused-media-report","get-login-security-report","get-2fa-report","list-products","get-store-overview","get-hq-status"],"scope":"full"}',0,'ok','Answered in 0.0 s.',1798533579,1,1798533579,'{"issuer":"http://127.0.0.1:10001","token_endpoint":"http://127.0.0.1:10001/wp-json/classic-monks/v1/oauth/token","revocation_endpoint":"http://127.0.0.1:10001/wp-json/classic-monks/v1/oauth/revoke","client_id":"cmc_test_2"}',1,NULL);
INSERT INTO sites VALUES(2,'http://127.0.0.1:10002','Test Site','classic_monks','http://127.0.0.1:10002/wp-json/classic-monks/v1/mcp','{"issuer":"http://127.0.0.1:10002/classic-monks/v1","token_endpoint":"http://127.0.0.1:10002/wp-json/classic-monks/v1/oauth/token","revocation_endpoint":"http://127.0.0.1:10002/wp-json/classic-monks/v1/oauth/revoke","client_id":"cmc_test_1"}',NULL,'7.1.3','8.4.26','2.6.0-dev','{"abilities":["get-posts","update-post","get-site-snapshot","list-plugin-versions","update-plugin","rollback-plugin","activate-plugin","deactivate-plugin","uninstall-plugin","set-plugin-auto-update","install-plugin","install-zip","get-http-status","get-error-log-since","verify-core-checksums","verify-plugin-checksums","list-post-types","get-post-by-id","get-terms","get-media","create-post","delete-post","import-media-from-url","get-post-meta","list-revisions","restore-revision","untrash-post","upload-media","update-media","replace-media","restore-replaced-media","trash-media","restore-media","get-acf-fields","update-acf-fields","get-users","create-user","update-user","delete-user","send-password-reset","get-comments","moderate-comment","reply-to-comment","create-login-link","get-features","update-features","get-settings-schema","get-settings","update-settings","list-ai-activity","undo-operation","list-pending-approvals","get-404-report","get-search-report","get-unused-media-report","get-login-security-report","get-2fa-report","list-products","get-store-overview","update-products","get-hq-status"],"approvals":true,"connector":{"hosts":[{"connector":"1.1.0","name":"Classic Monks Pro","version":"2.6.0-dev"},{"connector":"1.1.0","name":"WP Sites HQ","version":"1.0.0"}],"version":"1.1.0"},"degraded":false,"environment":"local","hq_status":true,"modules":{"ai":true,"bricks":false,"woocommerce":true},"operator":true,"pending_approvals":0,"plugin":{"name":"Classic Monks Pro","version":"2.6.0-dev"},"read_only":["get-posts","get-site-snapshot","list-plugin-versions","get-http-status","get-error-log-since","verify-core-checksums","verify-plugin-checksums","list-post-types","get-post-by-id","get-terms","get-media","get-post-meta","list-revisions","get-acf-fields","get-users","get-comments","get-features","get-settings-schema","get-settings","list-ai-activity","list-pending-approvals","get-404-report","get-search-report","get-unused-media-report","get-login-security-report","get-2fa-report","list-products","get-store-overview","get-hq-status"],"scope":"full"}',0,'ok','Answered in 0.0 s.',1798533579,NULL,1798533579,NULL,1,NULL);
INSERT INTO sites VALUES(3,'http://127.0.0.1:10003','Test Site','basic','http://127.0.0.1:10003/wp-json/',NULL,'admin','7.1.4','8.4.26',NULL,'{"activate_plugins":true,"edit_posts":true,"install_plugins":true,"manage_options":true,"roles":["administrator"],"user":"admin"}',0,'ok','Answered in 0.0 s.',1798533579,NULL,1798533579,NULL,2,NULL);
INSERT INTO sites VALUES(4,'http://127.0.0.1:10004','Test Site','classic_monks','http://127.0.0.1:10004/wp-json/classic-monks/v1/mcp','{"issuer":"http://127.0.0.1:10004","token_endpoint":"http://127.0.0.1:10004/wp-json/classic-monks/v1/oauth/token","revocation_endpoint":"http://127.0.0.1:10004/wp-json/classic-monks/v1/oauth/revoke","client_id":"cmc_test_1"}',NULL,'7.1.3','8.4.26','2.6.0-dev','{"abilities":["get-posts","update-post","get-site-snapshot","list-plugin-versions","update-plugin","rollback-plugin","activate-plugin","deactivate-plugin","uninstall-plugin","set-plugin-auto-update","install-plugin","install-zip","get-http-status","get-error-log-since","verify-core-checksums","verify-plugin-checksums","list-post-types","get-post-by-id","get-terms","get-media","create-post","delete-post","import-media-from-url","get-post-meta","list-revisions","restore-revision","untrash-post","upload-media","update-media","replace-media","restore-replaced-media","trash-media","restore-media","get-acf-fields","update-acf-fields","get-users","create-user","update-user","delete-user","send-password-reset","get-comments","moderate-comment","reply-to-comment","create-login-link","get-features","update-features","get-settings-schema","get-settings","update-settings","list-ai-activity","undo-operation","list-pending-approvals","get-404-report","get-search-report","get-unused-media-report","get-login-security-report","get-2fa-report","list-products","get-store-overview","update-products","get-hq-status"],"approvals":true,"connector":{"hosts":[{"connector":"1.1.0","name":"Classic Monks Pro","version":"2.6.0-dev"},{"connector":"1.1.0","name":"WP Sites HQ","version":"1.0.0"}],"version":"1.1.0"},"degraded":false,"environment":"local","hq_status":true,"modules":{"ai":true,"bricks":false,"woocommerce":true},"operator":true,"pending_approvals":0,"plugin":{"name":"Classic Monks Pro","version":"2.6.0-dev"},"read_only":["get-posts","get-site-snapshot","list-plugin-versions","get-http-status","get-error-log-since","verify-core-checksums","verify-plugin-checksums","list-post-types","get-post-by-id","get-terms","get-media","get-post-meta","list-revisions","get-acf-fields","get-users","get-comments","get-features","get-settings-schema","get-settings","list-ai-activity","list-pending-approvals","get-404-report","get-search-report","get-unused-media-report","get-login-security-report","get-2fa-report","list-products","get-store-overview","get-hq-status"],"scope":"full"}',1,'down','The site had an error answering. Try again in a minute.',1798533587,NULL,1798533579,NULL,NULL,NULL);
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
INSERT INTO site_notes VALUES(1,1,unistr('Call Ana before a big update.\u000aShe is in from 9.'),1798533579);
INSERT INTO site_notes VALUES(2,3,'It''s the "old" host; moves in spring.',1798533579);
CREATE TABLE inventory (
    site_id    INTEGER PRIMARY KEY REFERENCES sites (id) ON DELETE CASCADE,
    snapshot   TEXT NOT NULL,
    fetched_at INTEGER NOT NULL DEFAULT (unixepoch())
) STRICT;
INSERT INTO inventory VALUES(1,'{"wordpress":"7.1.3","wordpress_update":null,"plugins":[{"id":"woocommerce/woocommerce.php","name":"WooCommerce","version":"10.3.0","active":true,"auto_update":false,"update":null}],"themes":[{"id":"twentytwentyfive","name":"Twenty Twenty-Five","version":"1.2","active":true,"auto_update":false,"update":null}],"translations":0,"updates_known":true,"needs_credentials":false}',1798533589);
INSERT INTO inventory VALUES(2,'{"wordpress":"7.1.3","wordpress_update":null,"plugins":[{"id":"woocommerce/woocommerce.php","name":"WooCommerce","version":"10.2.0","active":true,"auto_update":false,"update":"10.3.0"}],"themes":[{"id":"twentytwentyfive","name":"Twenty Twenty-Five","version":"1.2","active":true,"auto_update":false,"update":null}],"translations":0,"updates_known":true,"needs_credentials":false}',1798533589);
INSERT INTO inventory VALUES(3,'{"wordpress":"7.1.4","wordpress_update":null,"plugins":[{"id":"woocommerce/woocommerce.php","name":"WooCommerce","version":"10.2.0","active":true,"auto_update":null,"update":null}],"themes":[{"id":"twentytwentyfive","name":"Twenty Twenty-Five","version":"1.2","active":true,"auto_update":null,"update":null}],"translations":0,"updates_known":false,"needs_credentials":false}',1798533582);
INSERT INTO inventory VALUES(4,'{"wordpress":"7.1.3","wordpress_update":null,"plugins":[{"id":"woocommerce/woocommerce.php","name":"WooCommerce","version":"10.2.0","active":true,"auto_update":false,"update":"10.3.0"}],"themes":[{"id":"twentytwentyfive","name":"Twenty Twenty-Five","version":"1.2","active":true,"auto_update":false,"update":null}],"translations":0,"updates_known":true,"needs_credentials":false}',1798533584);
CREATE TABLE jobs (
    id          INTEGER PRIMARY KEY,
    title       TEXT NOT NULL,
    created_at  INTEGER NOT NULL DEFAULT (unixepoch()),
    finished_at INTEGER
, proposed_by TEXT NOT NULL DEFAULT 'human'
    CHECK (proposed_by IN ('human', 'agent')), confirmed_at INTEGER, declined_at INTEGER, agent_app TEXT) STRICT;
INSERT INTO jobs VALUES(1,'Update WooCommerce',1798533589,1798533589,'human',1798533589,NULL,NULL);
INSERT INTO jobs VALUES(2,'Update WooCommerce on staging',1798533589,1798533589,'human',1798533589,NULL,NULL);
INSERT INTO jobs VALUES(3,'Publish "Closed on Monday"',1798533589,1798533589,'human',1798533589,NULL,NULL);
INSERT INTO jobs VALUES(4,'Update WordPress on the bakery',1798533589,NULL,'agent',NULL,NULL,'Claude');
INSERT INTO jobs VALUES(5,'Update the bike shop',1798533589,1798533589,'agent',NULL,1798533589,'Cursor');
INSERT INTO jobs VALUES(6,'Nobody answered this one',1796805589,NULL,'agent',NULL,NULL,NULL);
INSERT INTO jobs VALUES(7,'Update everything',1798533590,NULL,'human',1798533590,NULL,NULL);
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
INSERT INTO activity VALUES(1,1798533589,'human',1,'Test Site','Update WooCommerce','done','Updated. The site works after the update.');
INSERT INTO activity VALUES(2,1798533589,'human',2,'Test Site','Update WooCommerce','failed','The update could not be installed.');
INSERT INTO activity VALUES(3,1798533589,'human',1,'Test Site','Publish “Closed on Monday”','done','Published at http://127.0.0.1:10001/?p=101');
INSERT INTO activity VALUES(4,1798533589,'human',3,'Test Site','Publish “Closed on Monday”','done','Published at http://127.0.0.1:10003/?p=101');
INSERT INTO activity VALUES(5,1798533589,'agent',NULL,'','Proposed a plan: Update WordPress on the bakery','waiting','1 change on 1 site. Waiting for you to confirm it under AI.');
INSERT INTO activity VALUES(6,1798533589,'agent',NULL,'','Proposed a plan: Update the bike shop','waiting','1 change on 1 site. Waiting for you to confirm it under AI.');
INSERT INTO activity VALUES(7,1798533589,'human',NULL,'','Declined the plan: Update the bike shop','done','Proposed by an AI agent. Nothing changed.');
INSERT INTO activity VALUES(8,1798533589,'agent',NULL,'','Proposed a plan: Nobody answered this one','waiting','1 change on 1 site. Waiting for you to confirm it under AI.');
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
INSERT INTO lookups VALUES('core/7.1.3',1798533581,'{"name":null,"vulnerability":null}');
INSERT INTO lookups VALUES('plugin/woocommerce',1798533581,'{"closed":0,"latest":"1","name":"WooCommerce","vulnerability":[{"name":"WooCommerce < 10.3","operator":{"max_operator":"lt","max_version":"10.3.0","unfixed":"0"},"source":[{"id":"CVE-0000-1","link":"https://example.com/hole","name":"Made up"}]}]}');
INSERT INTO lookups VALUES('theme/twentytwentyfive',1798533581,'{"name":null,"vulnerability":null}');
INSERT INTO lookups VALUES('core/7.1.4',1798533584,'{"name":null,"vulnerability":null}');
CREATE TABLE security (
    site_id    INTEGER PRIMARY KEY REFERENCES sites (id) ON DELETE CASCADE,
    checked_at INTEGER NOT NULL,
    report     TEXT NOT NULL
) STRICT;
INSERT INTO security VALUES(1,1798533581,'{"site_id":1,"checked_at":1798533581,"vulnerabilities":[{"kind":"plugin","id":"woocommerce/woocommerce.php","name":"WooCommerce","installed":"10.2.0","title":"Made up","severity":null,"fixed_in":"10.3.0","link":"https://example.com/hole"}],"abandoned":[{"id":"woocommerce/woocommerce.php","name":"WooCommerce","version":"10.2.0","last_updated":1,"closed":false,"reason":null}],"checksums":{"checked":2,"not_verifiable":[],"changed":[]},"notes":[]}');
INSERT INTO security VALUES(2,1798533582,'{"site_id":2,"checked_at":1798533582,"vulnerabilities":[{"kind":"plugin","id":"woocommerce/woocommerce.php","name":"WooCommerce","installed":"10.2.0","title":"Made up","severity":null,"fixed_in":"10.3.0","link":"https://example.com/hole"}],"abandoned":[{"id":"woocommerce/woocommerce.php","name":"WooCommerce","version":"10.2.0","last_updated":1,"closed":false,"reason":null}],"checksums":{"checked":2,"not_verifiable":[],"changed":[]},"notes":[]}');
INSERT INTO security VALUES(3,1798533584,'{"site_id":3,"checked_at":1798533584,"vulnerabilities":[{"kind":"plugin","id":"woocommerce/woocommerce.php","name":"WooCommerce","installed":"10.2.0","title":"Made up","severity":null,"fixed_in":"10.3.0","link":"https://example.com/hole"}],"abandoned":[{"id":"woocommerce/woocommerce.php","name":"WooCommerce","version":"10.2.0","last_updated":1,"closed":false,"reason":null}],"checksums":null,"notes":["Checksums need the WP Sites HQ plugin, Classic Monks or Classic Monks Pro on the site."]}');
INSERT INTO security VALUES(4,1798533586,'{"site_id":4,"checked_at":1798533586,"vulnerabilities":[{"kind":"plugin","id":"woocommerce/woocommerce.php","name":"WooCommerce","installed":"10.2.0","title":"Made up","severity":null,"fixed_in":"10.3.0","link":"https://example.com/hole"}],"abandoned":[{"id":"woocommerce/woocommerce.php","name":"WooCommerce","version":"10.2.0","last_updated":1,"closed":false,"reason":null}],"checksums":{"checked":2,"not_verifiable":[],"changed":[]},"notes":[]}');
CREATE TABLE uptime (
    site_id INTEGER NOT NULL REFERENCES sites (id) ON DELETE CASCADE,
    at      INTEGER NOT NULL DEFAULT (unixepoch()),
    up      INTEGER NOT NULL,
    status  INTEGER NOT NULL,
    ms      INTEGER NOT NULL,
    error   TEXT NOT NULL DEFAULT ''
) STRICT;
INSERT INTO uptime VALUES(1,1798533581,1,200,1,'');
INSERT INTO uptime VALUES(2,1798533582,1,200,2,'');
INSERT INTO uptime VALUES(3,1798533584,1,200,1,'');
INSERT INTO uptime VALUES(4,1798533586,1,200,2,'');
INSERT INTO uptime VALUES(4,1798533586,0,503,0,'The home page answered 503.');
INSERT INTO uptime VALUES(1,1798360789,1,200,80,'');
INSERT INTO uptime VALUES(1,1798361089,1,200,81,'');
INSERT INTO uptime VALUES(1,1798361389,1,200,82,'');
INSERT INTO uptime VALUES(1,1798361689,1,200,83,'');
INSERT INTO uptime VALUES(1,1798361989,1,200,84,'');
INSERT INTO uptime VALUES(1,1798362289,1,200,85,'');
INSERT INTO uptime VALUES(1,1798362589,1,200,86,'');
INSERT INTO uptime VALUES(1,1798362889,1,200,87,'');
INSERT INTO uptime VALUES(1,1798363189,1,200,88,'');
INSERT INTO uptime VALUES(1,1798363489,1,200,89,'');
INSERT INTO uptime VALUES(1,1798363789,1,200,90,'');
INSERT INTO uptime VALUES(1,1798364089,1,200,91,'');
INSERT INTO uptime VALUES(1,1798364389,1,200,92,'');
INSERT INTO uptime VALUES(1,1798364689,1,200,93,'');
INSERT INTO uptime VALUES(1,1798364989,1,200,94,'');
INSERT INTO uptime VALUES(1,1798365289,1,200,95,'');
INSERT INTO uptime VALUES(1,1798365589,1,200,96,'');
INSERT INTO uptime VALUES(1,1798365889,1,200,97,'');
INSERT INTO uptime VALUES(1,1798366189,1,200,98,'');
INSERT INTO uptime VALUES(1,1798366489,1,200,99,'');
INSERT INTO uptime VALUES(1,1798366789,1,200,100,'');
INSERT INTO uptime VALUES(1,1798367089,1,200,101,'');
INSERT INTO uptime VALUES(1,1798367389,1,200,102,'');
INSERT INTO uptime VALUES(1,1798367689,1,200,103,'');
INSERT INTO uptime VALUES(1,1798367989,1,200,104,'');
INSERT INTO uptime VALUES(1,1798368289,1,200,105,'');
INSERT INTO uptime VALUES(1,1798368589,1,200,106,'');
INSERT INTO uptime VALUES(1,1798368889,1,200,107,'');
INSERT INTO uptime VALUES(1,1798369189,1,200,108,'');
INSERT INTO uptime VALUES(1,1798369489,1,200,109,'');
INSERT INTO uptime VALUES(1,1798369789,1,200,110,'');
INSERT INTO uptime VALUES(1,1798370089,1,200,111,'');
INSERT INTO uptime VALUES(1,1798370389,1,200,112,'');
INSERT INTO uptime VALUES(1,1798370689,1,200,113,'');
INSERT INTO uptime VALUES(1,1798370989,1,200,114,'');
INSERT INTO uptime VALUES(1,1798371289,1,200,115,'');
INSERT INTO uptime VALUES(1,1798371589,1,200,116,'');
INSERT INTO uptime VALUES(1,1798371889,1,200,117,'');
INSERT INTO uptime VALUES(1,1798372189,1,200,118,'');
INSERT INTO uptime VALUES(1,1798372489,1,200,119,'');
INSERT INTO uptime VALUES(1,1798372789,1,200,80,'');
INSERT INTO uptime VALUES(1,1798373089,1,200,81,'');
INSERT INTO uptime VALUES(1,1798373389,1,200,82,'');
INSERT INTO uptime VALUES(1,1798373689,1,200,83,'');
INSERT INTO uptime VALUES(1,1798373989,1,200,84,'');
INSERT INTO uptime VALUES(1,1798374289,1,200,85,'');
INSERT INTO uptime VALUES(1,1798374589,1,200,86,'');
INSERT INTO uptime VALUES(1,1798374889,1,200,87,'');
INSERT INTO uptime VALUES(1,1798375189,1,200,88,'');
INSERT INTO uptime VALUES(1,1798375489,1,200,89,'');
INSERT INTO uptime VALUES(1,1798375789,1,200,90,'');
INSERT INTO uptime VALUES(1,1798376089,1,200,91,'');
INSERT INTO uptime VALUES(1,1798376389,1,200,92,'');
INSERT INTO uptime VALUES(1,1798376689,1,200,93,'');
INSERT INTO uptime VALUES(1,1798376989,1,200,94,'');
INSERT INTO uptime VALUES(1,1798377289,1,200,95,'');
INSERT INTO uptime VALUES(1,1798377589,1,200,96,'');
INSERT INTO uptime VALUES(1,1798377889,1,200,97,'');
INSERT INTO uptime VALUES(1,1798378189,1,200,98,'');
INSERT INTO uptime VALUES(1,1798378489,1,200,99,'');
INSERT INTO uptime VALUES(1,1798378789,1,200,100,'');
INSERT INTO uptime VALUES(1,1798379089,1,200,101,'');
INSERT INTO uptime VALUES(1,1798379389,1,200,102,'');
INSERT INTO uptime VALUES(1,1798379689,1,200,103,'');
INSERT INTO uptime VALUES(1,1798379989,1,200,104,'');
INSERT INTO uptime VALUES(1,1798380289,1,200,105,'');
INSERT INTO uptime VALUES(1,1798380589,1,200,106,'');
INSERT INTO uptime VALUES(1,1798380889,1,200,107,'');
INSERT INTO uptime VALUES(1,1798381189,1,200,108,'');
INSERT INTO uptime VALUES(1,1798381489,1,200,109,'');
INSERT INTO uptime VALUES(1,1798381789,1,200,110,'');
INSERT INTO uptime VALUES(1,1798382089,1,200,111,'');
INSERT INTO uptime VALUES(1,1798382389,1,200,112,'');
INSERT INTO uptime VALUES(1,1798382689,1,200,113,'');
INSERT INTO uptime VALUES(1,1798382989,1,200,114,'');
INSERT INTO uptime VALUES(1,1798383289,1,200,115,'');
INSERT INTO uptime VALUES(1,1798383589,1,200,116,'');
INSERT INTO uptime VALUES(1,1798383889,1,200,117,'');
INSERT INTO uptime VALUES(1,1798384189,1,200,118,'');
INSERT INTO uptime VALUES(1,1798384489,1,200,119,'');
INSERT INTO uptime VALUES(1,1798384789,1,200,80,'');
INSERT INTO uptime VALUES(1,1798385089,1,200,81,'');
INSERT INTO uptime VALUES(1,1798385389,1,200,82,'');
INSERT INTO uptime VALUES(1,1798385689,1,200,83,'');
INSERT INTO uptime VALUES(1,1798385989,1,200,84,'');
INSERT INTO uptime VALUES(1,1798386289,1,200,85,'');
INSERT INTO uptime VALUES(1,1798386589,1,200,86,'');
INSERT INTO uptime VALUES(1,1798386889,1,200,87,'');
INSERT INTO uptime VALUES(1,1798387189,1,200,88,'');
INSERT INTO uptime VALUES(1,1798387489,1,200,89,'');
INSERT INTO uptime VALUES(1,1798387789,1,200,90,'');
INSERT INTO uptime VALUES(1,1798388089,1,200,91,'');
INSERT INTO uptime VALUES(1,1798388389,1,200,92,'');
INSERT INTO uptime VALUES(1,1798388689,1,200,93,'');
INSERT INTO uptime VALUES(1,1798388989,1,200,94,'');
INSERT INTO uptime VALUES(1,1798389289,1,200,95,'');
INSERT INTO uptime VALUES(1,1798389589,1,200,96,'');
INSERT INTO uptime VALUES(1,1798389889,1,200,97,'');
INSERT INTO uptime VALUES(1,1798390189,1,200,98,'');
INSERT INTO uptime VALUES(1,1798390489,1,200,99,'');
INSERT INTO uptime VALUES(1,1798414789,1,200,100,'');
INSERT INTO uptime VALUES(1,1798415089,1,200,101,'');
INSERT INTO uptime VALUES(1,1798415389,1,200,102,'');
INSERT INTO uptime VALUES(1,1798415689,1,200,103,'');
INSERT INTO uptime VALUES(1,1798415989,1,200,104,'');
INSERT INTO uptime VALUES(1,1798416289,1,200,105,'');
INSERT INTO uptime VALUES(1,1798416589,1,200,106,'');
INSERT INTO uptime VALUES(1,1798416889,1,200,107,'');
INSERT INTO uptime VALUES(1,1798417189,1,200,108,'');
INSERT INTO uptime VALUES(1,1798417489,1,200,109,'');
INSERT INTO uptime VALUES(1,1798417789,1,200,110,'');
INSERT INTO uptime VALUES(1,1798418089,1,200,111,'');
INSERT INTO uptime VALUES(1,1798418389,1,200,112,'');
INSERT INTO uptime VALUES(1,1798418689,1,200,113,'');
INSERT INTO uptime VALUES(1,1798418989,1,200,114,'');
INSERT INTO uptime VALUES(1,1798419289,1,200,115,'');
INSERT INTO uptime VALUES(1,1798419589,1,200,116,'');
INSERT INTO uptime VALUES(1,1798419889,1,200,117,'');
INSERT INTO uptime VALUES(1,1798420189,1,200,118,'');
INSERT INTO uptime VALUES(1,1798420489,1,200,119,'');
INSERT INTO uptime VALUES(1,1798420789,1,200,80,'');
INSERT INTO uptime VALUES(1,1798421089,1,200,81,'');
INSERT INTO uptime VALUES(1,1798421389,1,200,82,'');
INSERT INTO uptime VALUES(1,1798421689,1,200,83,'');
INSERT INTO uptime VALUES(1,1798421989,1,200,84,'');
INSERT INTO uptime VALUES(1,1798422289,1,200,85,'');
INSERT INTO uptime VALUES(1,1798422589,1,200,86,'');
INSERT INTO uptime VALUES(1,1798422889,1,200,87,'');
INSERT INTO uptime VALUES(1,1798423189,1,200,88,'');
INSERT INTO uptime VALUES(1,1798423489,1,200,89,'');
INSERT INTO uptime VALUES(1,1798423789,1,200,90,'');
INSERT INTO uptime VALUES(1,1798424089,1,200,91,'');
INSERT INTO uptime VALUES(1,1798424389,1,200,92,'');
INSERT INTO uptime VALUES(1,1798424689,1,200,93,'');
INSERT INTO uptime VALUES(1,1798424989,1,200,94,'');
INSERT INTO uptime VALUES(1,1798425289,1,200,95,'');
INSERT INTO uptime VALUES(1,1798425589,1,200,96,'');
INSERT INTO uptime VALUES(1,1798425889,1,200,97,'');
INSERT INTO uptime VALUES(1,1798426189,1,200,98,'');
INSERT INTO uptime VALUES(1,1798426489,1,200,99,'');
INSERT INTO uptime VALUES(1,1798426789,1,200,100,'');
INSERT INTO uptime VALUES(1,1798427089,1,200,101,'');
INSERT INTO uptime VALUES(1,1798427389,1,200,102,'');
INSERT INTO uptime VALUES(1,1798427689,1,200,103,'');
INSERT INTO uptime VALUES(1,1798427989,1,200,104,'');
INSERT INTO uptime VALUES(1,1798428289,1,200,105,'');
INSERT INTO uptime VALUES(1,1798428589,1,200,106,'');
INSERT INTO uptime VALUES(1,1798428889,1,200,107,'');
INSERT INTO uptime VALUES(1,1798429189,1,200,108,'');
INSERT INTO uptime VALUES(1,1798429489,1,200,109,'');
INSERT INTO uptime VALUES(1,1798429789,1,200,110,'');
INSERT INTO uptime VALUES(1,1798430089,1,200,111,'');
INSERT INTO uptime VALUES(1,1798430389,1,200,112,'');
INSERT INTO uptime VALUES(1,1798430689,1,200,113,'');
INSERT INTO uptime VALUES(1,1798430989,1,200,114,'');
INSERT INTO uptime VALUES(1,1798431289,1,200,115,'');
INSERT INTO uptime VALUES(1,1798431589,1,200,116,'');
INSERT INTO uptime VALUES(1,1798431889,1,200,117,'');
INSERT INTO uptime VALUES(1,1798432189,1,200,118,'');
INSERT INTO uptime VALUES(1,1798432489,1,200,119,'');
INSERT INTO uptime VALUES(1,1798432789,1,200,80,'');
INSERT INTO uptime VALUES(1,1798433089,1,200,81,'');
INSERT INTO uptime VALUES(1,1798433389,1,200,82,'');
INSERT INTO uptime VALUES(1,1798433689,1,200,83,'');
INSERT INTO uptime VALUES(1,1798433989,1,200,84,'');
INSERT INTO uptime VALUES(1,1798434289,1,200,85,'');
INSERT INTO uptime VALUES(1,1798434589,1,200,86,'');
INSERT INTO uptime VALUES(1,1798434889,1,200,87,'');
INSERT INTO uptime VALUES(1,1798435189,1,200,88,'');
INSERT INTO uptime VALUES(1,1798435489,1,200,89,'');
INSERT INTO uptime VALUES(1,1798435789,1,200,90,'');
INSERT INTO uptime VALUES(1,1798436089,1,200,91,'');
INSERT INTO uptime VALUES(1,1798436389,1,200,92,'');
INSERT INTO uptime VALUES(1,1798436689,1,200,93,'');
INSERT INTO uptime VALUES(1,1798436989,1,200,94,'');
INSERT INTO uptime VALUES(1,1798437289,1,200,95,'');
INSERT INTO uptime VALUES(1,1798437589,1,200,96,'');
INSERT INTO uptime VALUES(1,1798437889,1,200,97,'');
INSERT INTO uptime VALUES(1,1798438189,1,200,98,'');
INSERT INTO uptime VALUES(1,1798438489,1,200,99,'');
INSERT INTO uptime VALUES(1,1798438789,1,200,100,'');
INSERT INTO uptime VALUES(1,1798439089,1,200,101,'');
INSERT INTO uptime VALUES(1,1798439389,1,200,102,'');
INSERT INTO uptime VALUES(1,1798439689,1,200,103,'');
INSERT INTO uptime VALUES(1,1798439989,1,200,104,'');
INSERT INTO uptime VALUES(1,1798440289,1,200,105,'');
INSERT INTO uptime VALUES(1,1798440589,1,200,106,'');
INSERT INTO uptime VALUES(1,1798440889,1,200,107,'');
INSERT INTO uptime VALUES(1,1798441189,1,200,108,'');
INSERT INTO uptime VALUES(1,1798441489,1,200,109,'');
INSERT INTO uptime VALUES(1,1798441789,1,200,110,'');
INSERT INTO uptime VALUES(1,1798442089,1,200,111,'');
INSERT INTO uptime VALUES(1,1798442389,1,200,112,'');
INSERT INTO uptime VALUES(1,1798442689,1,200,113,'');
INSERT INTO uptime VALUES(1,1798442989,1,200,114,'');
INSERT INTO uptime VALUES(1,1798443289,1,200,115,'');
INSERT INTO uptime VALUES(1,1798443589,1,200,116,'');
INSERT INTO uptime VALUES(1,1798443889,1,200,117,'');
INSERT INTO uptime VALUES(1,1798444189,1,200,118,'');
INSERT INTO uptime VALUES(1,1798444489,1,200,119,'');
INSERT INTO uptime VALUES(1,1798444789,1,200,80,'');
INSERT INTO uptime VALUES(1,1798445089,1,200,81,'');
INSERT INTO uptime VALUES(1,1798445389,1,200,82,'');
INSERT INTO uptime VALUES(1,1798445689,1,200,83,'');
INSERT INTO uptime VALUES(1,1798445989,1,200,84,'');
INSERT INTO uptime VALUES(1,1798446289,1,200,85,'');
INSERT INTO uptime VALUES(1,1798446589,1,200,86,'');
INSERT INTO uptime VALUES(1,1798446889,1,200,87,'');
INSERT INTO uptime VALUES(1,1798447189,1,200,88,'');
INSERT INTO uptime VALUES(1,1798447489,1,200,89,'');
INSERT INTO uptime VALUES(1,1798447789,1,200,90,'');
INSERT INTO uptime VALUES(1,1798448089,1,200,91,'');
INSERT INTO uptime VALUES(1,1798448389,1,200,92,'');
INSERT INTO uptime VALUES(1,1798448689,1,200,93,'');
INSERT INTO uptime VALUES(1,1798448989,1,200,94,'');
INSERT INTO uptime VALUES(1,1798449289,1,200,95,'');
INSERT INTO uptime VALUES(1,1798449589,1,200,96,'');
INSERT INTO uptime VALUES(1,1798449889,1,200,97,'');
INSERT INTO uptime VALUES(1,1798450189,1,200,98,'');
INSERT INTO uptime VALUES(1,1798450489,1,200,99,'');
INSERT INTO uptime VALUES(1,1798450789,0,503,100,'The home page answered 503.');
INSERT INTO uptime VALUES(1,1798451089,0,503,101,'The home page answered 503.');
INSERT INTO uptime VALUES(1,1798451389,0,503,102,'The home page answered 503.');
INSERT INTO uptime VALUES(1,1798451689,1,200,103,'');
INSERT INTO uptime VALUES(1,1798451989,1,200,104,'');
INSERT INTO uptime VALUES(1,1798452289,1,200,105,'');
INSERT INTO uptime VALUES(1,1798452589,1,200,106,'');
INSERT INTO uptime VALUES(1,1798452889,1,200,107,'');
INSERT INTO uptime VALUES(1,1798453189,1,200,108,'');
INSERT INTO uptime VALUES(1,1798453489,1,200,109,'');
INSERT INTO uptime VALUES(1,1798453789,1,200,110,'');
INSERT INTO uptime VALUES(1,1798454089,1,200,111,'');
INSERT INTO uptime VALUES(1,1798454389,1,200,112,'');
INSERT INTO uptime VALUES(1,1798454689,1,200,113,'');
INSERT INTO uptime VALUES(1,1798454989,1,200,114,'');
INSERT INTO uptime VALUES(1,1798455289,1,200,115,'');
INSERT INTO uptime VALUES(1,1798455589,1,200,116,'');
INSERT INTO uptime VALUES(1,1798455889,1,200,117,'');
INSERT INTO uptime VALUES(1,1798456189,1,200,118,'');
INSERT INTO uptime VALUES(1,1798456489,1,200,119,'');
INSERT INTO uptime VALUES(1,1798456789,1,200,80,'');
INSERT INTO uptime VALUES(1,1798457089,1,200,81,'');
INSERT INTO uptime VALUES(1,1798457389,1,200,82,'');
INSERT INTO uptime VALUES(1,1798457689,1,200,83,'');
INSERT INTO uptime VALUES(1,1798457989,1,200,84,'');
INSERT INTO uptime VALUES(1,1798458289,1,200,85,'');
INSERT INTO uptime VALUES(1,1798458589,1,200,86,'');
INSERT INTO uptime VALUES(1,1798458889,1,200,87,'');
INSERT INTO uptime VALUES(1,1798459189,1,200,88,'');
INSERT INTO uptime VALUES(1,1798459489,1,200,89,'');
INSERT INTO uptime VALUES(1,1798459789,1,200,90,'');
INSERT INTO uptime VALUES(1,1798460089,1,200,91,'');
INSERT INTO uptime VALUES(1,1798460389,1,200,92,'');
INSERT INTO uptime VALUES(1,1798460689,1,200,93,'');
INSERT INTO uptime VALUES(1,1798460989,1,200,94,'');
INSERT INTO uptime VALUES(1,1798461289,1,200,95,'');
INSERT INTO uptime VALUES(1,1798461589,1,200,96,'');
INSERT INTO uptime VALUES(1,1798461889,1,200,97,'');
INSERT INTO uptime VALUES(1,1798462189,1,200,98,'');
INSERT INTO uptime VALUES(1,1798462489,1,200,99,'');
INSERT INTO uptime VALUES(1,1798462789,1,200,100,'');
INSERT INTO uptime VALUES(1,1798463089,1,200,101,'');
INSERT INTO uptime VALUES(1,1798463389,1,200,102,'');
INSERT INTO uptime VALUES(1,1798463689,1,200,103,'');
INSERT INTO uptime VALUES(1,1798463989,1,200,104,'');
INSERT INTO uptime VALUES(1,1798464289,1,200,105,'');
INSERT INTO uptime VALUES(1,1798464589,1,200,106,'');
INSERT INTO uptime VALUES(1,1798464889,1,200,107,'');
INSERT INTO uptime VALUES(1,1798465189,1,200,108,'');
INSERT INTO uptime VALUES(1,1798465489,1,200,109,'');
INSERT INTO uptime VALUES(1,1798465789,1,200,110,'');
INSERT INTO uptime VALUES(1,1798466089,1,200,111,'');
INSERT INTO uptime VALUES(1,1798466389,1,200,112,'');
INSERT INTO uptime VALUES(1,1798466689,1,200,113,'');
INSERT INTO uptime VALUES(1,1798466989,1,200,114,'');
INSERT INTO uptime VALUES(1,1798467289,1,200,115,'');
INSERT INTO uptime VALUES(1,1798467589,1,200,116,'');
INSERT INTO uptime VALUES(1,1798467889,1,200,117,'');
INSERT INTO uptime VALUES(1,1798468189,1,200,118,'');
INSERT INTO uptime VALUES(1,1798468489,1,200,119,'');
INSERT INTO uptime VALUES(1,1798468789,1,200,80,'');
INSERT INTO uptime VALUES(1,1798469089,1,200,81,'');
INSERT INTO uptime VALUES(1,1798469389,1,200,82,'');
INSERT INTO uptime VALUES(1,1798469689,1,200,83,'');
INSERT INTO uptime VALUES(1,1798469989,1,200,84,'');
INSERT INTO uptime VALUES(1,1798470289,1,200,85,'');
INSERT INTO uptime VALUES(1,1798470589,1,200,86,'');
INSERT INTO uptime VALUES(1,1798470889,1,200,87,'');
INSERT INTO uptime VALUES(1,1798471189,1,200,88,'');
INSERT INTO uptime VALUES(1,1798471489,1,200,89,'');
INSERT INTO uptime VALUES(1,1798471789,1,200,90,'');
INSERT INTO uptime VALUES(1,1798472089,1,200,91,'');
INSERT INTO uptime VALUES(1,1798472389,1,200,92,'');
INSERT INTO uptime VALUES(1,1798472689,1,200,93,'');
INSERT INTO uptime VALUES(1,1798472989,1,200,94,'');
INSERT INTO uptime VALUES(1,1798473289,1,200,95,'');
INSERT INTO uptime VALUES(1,1798473589,1,200,96,'');
INSERT INTO uptime VALUES(1,1798473889,1,200,97,'');
INSERT INTO uptime VALUES(1,1798474189,1,200,98,'');
INSERT INTO uptime VALUES(1,1798474489,1,200,99,'');
INSERT INTO uptime VALUES(1,1798474789,1,200,100,'');
INSERT INTO uptime VALUES(1,1798475089,1,200,101,'');
INSERT INTO uptime VALUES(1,1798475389,1,200,102,'');
INSERT INTO uptime VALUES(1,1798475689,1,200,103,'');
INSERT INTO uptime VALUES(1,1798475989,1,200,104,'');
INSERT INTO uptime VALUES(1,1798476289,1,200,105,'');
INSERT INTO uptime VALUES(1,1798476589,1,200,106,'');
INSERT INTO uptime VALUES(1,1798476889,1,200,107,'');
INSERT INTO uptime VALUES(1,1798477189,1,200,108,'');
INSERT INTO uptime VALUES(1,1798477489,1,200,109,'');
INSERT INTO uptime VALUES(1,1798477789,1,200,110,'');
INSERT INTO uptime VALUES(1,1798478089,1,200,111,'');
INSERT INTO uptime VALUES(1,1798478389,1,200,112,'');
INSERT INTO uptime VALUES(1,1798478689,1,200,113,'');
INSERT INTO uptime VALUES(1,1798478989,1,200,114,'');
INSERT INTO uptime VALUES(1,1798479289,1,200,115,'');
INSERT INTO uptime VALUES(1,1798479589,1,200,116,'');
INSERT INTO uptime VALUES(1,1798479889,1,200,117,'');
INSERT INTO uptime VALUES(1,1798480189,1,200,118,'');
INSERT INTO uptime VALUES(1,1798480489,1,200,119,'');
INSERT INTO uptime VALUES(1,1798480789,1,200,80,'');
INSERT INTO uptime VALUES(1,1798481089,1,200,81,'');
INSERT INTO uptime VALUES(1,1798481389,1,200,82,'');
INSERT INTO uptime VALUES(1,1798481689,1,200,83,'');
INSERT INTO uptime VALUES(1,1798481989,1,200,84,'');
INSERT INTO uptime VALUES(1,1798482289,1,200,85,'');
INSERT INTO uptime VALUES(1,1798482589,1,200,86,'');
INSERT INTO uptime VALUES(1,1798482889,1,200,87,'');
INSERT INTO uptime VALUES(1,1798483189,1,200,88,'');
INSERT INTO uptime VALUES(1,1798483489,1,200,89,'');
INSERT INTO uptime VALUES(1,1798483789,1,200,90,'');
INSERT INTO uptime VALUES(1,1798484089,1,200,91,'');
INSERT INTO uptime VALUES(1,1798484389,1,200,92,'');
INSERT INTO uptime VALUES(1,1798484689,1,200,93,'');
INSERT INTO uptime VALUES(1,1798484989,1,200,94,'');
INSERT INTO uptime VALUES(1,1798485289,1,200,95,'');
INSERT INTO uptime VALUES(1,1798485589,1,200,96,'');
INSERT INTO uptime VALUES(1,1798485889,1,200,97,'');
INSERT INTO uptime VALUES(1,1798486189,1,200,98,'');
INSERT INTO uptime VALUES(1,1798486489,1,200,99,'');
INSERT INTO uptime VALUES(1,1798486789,1,200,100,'');
INSERT INTO uptime VALUES(1,1798487089,1,200,101,'');
INSERT INTO uptime VALUES(1,1798487389,1,200,102,'');
INSERT INTO uptime VALUES(1,1798487689,1,200,103,'');
INSERT INTO uptime VALUES(1,1798487989,1,200,104,'');
INSERT INTO uptime VALUES(1,1798488289,1,200,105,'');
INSERT INTO uptime VALUES(1,1798488589,1,200,106,'');
INSERT INTO uptime VALUES(1,1798488889,1,200,107,'');
INSERT INTO uptime VALUES(1,1798489189,1,200,108,'');
INSERT INTO uptime VALUES(1,1798489489,1,200,109,'');
INSERT INTO uptime VALUES(1,1798489789,1,200,110,'');
INSERT INTO uptime VALUES(1,1798490089,1,200,111,'');
INSERT INTO uptime VALUES(1,1798490389,1,200,112,'');
INSERT INTO uptime VALUES(1,1798490689,1,200,113,'');
INSERT INTO uptime VALUES(1,1798490989,1,200,114,'');
INSERT INTO uptime VALUES(1,1798491289,1,200,115,'');
INSERT INTO uptime VALUES(1,1798491589,1,200,116,'');
INSERT INTO uptime VALUES(1,1798491889,1,200,117,'');
INSERT INTO uptime VALUES(1,1798492189,1,200,118,'');
INSERT INTO uptime VALUES(1,1798492489,1,200,119,'');
INSERT INTO uptime VALUES(1,1798492789,1,200,80,'');
INSERT INTO uptime VALUES(1,1798493089,1,200,81,'');
INSERT INTO uptime VALUES(1,1798493389,1,200,82,'');
INSERT INTO uptime VALUES(1,1798493689,1,200,83,'');
INSERT INTO uptime VALUES(1,1798493989,1,200,84,'');
INSERT INTO uptime VALUES(1,1798494289,1,200,85,'');
INSERT INTO uptime VALUES(1,1798494589,1,200,86,'');
INSERT INTO uptime VALUES(1,1798494889,1,200,87,'');
INSERT INTO uptime VALUES(1,1798495189,1,200,88,'');
INSERT INTO uptime VALUES(1,1798495489,1,200,89,'');
INSERT INTO uptime VALUES(1,1798495789,1,200,90,'');
INSERT INTO uptime VALUES(1,1798496089,1,200,91,'');
INSERT INTO uptime VALUES(1,1798496389,1,200,92,'');
INSERT INTO uptime VALUES(1,1798496689,1,200,93,'');
INSERT INTO uptime VALUES(1,1798496989,1,200,94,'');
INSERT INTO uptime VALUES(1,1798497289,1,200,95,'');
INSERT INTO uptime VALUES(1,1798497589,1,200,96,'');
INSERT INTO uptime VALUES(1,1798497889,1,200,97,'');
INSERT INTO uptime VALUES(1,1798498189,1,200,98,'');
INSERT INTO uptime VALUES(1,1798498489,1,200,99,'');
INSERT INTO uptime VALUES(1,1798498789,1,200,100,'');
INSERT INTO uptime VALUES(1,1798499089,1,200,101,'');
INSERT INTO uptime VALUES(1,1798499389,1,200,102,'');
INSERT INTO uptime VALUES(1,1798499689,1,200,103,'');
INSERT INTO uptime VALUES(1,1798499989,1,200,104,'');
INSERT INTO uptime VALUES(1,1798500289,1,200,105,'');
INSERT INTO uptime VALUES(1,1798500589,1,200,106,'');
INSERT INTO uptime VALUES(1,1798500889,1,200,107,'');
INSERT INTO uptime VALUES(1,1798501189,1,200,108,'');
INSERT INTO uptime VALUES(1,1798501489,1,200,109,'');
INSERT INTO uptime VALUES(1,1798501789,1,200,110,'');
INSERT INTO uptime VALUES(1,1798502089,1,200,111,'');
INSERT INTO uptime VALUES(1,1798502389,1,200,112,'');
INSERT INTO uptime VALUES(1,1798502689,1,200,113,'');
INSERT INTO uptime VALUES(1,1798502989,1,200,114,'');
INSERT INTO uptime VALUES(1,1798503289,1,200,115,'');
INSERT INTO uptime VALUES(1,1798503589,1,200,116,'');
INSERT INTO uptime VALUES(1,1798503889,1,200,117,'');
INSERT INTO uptime VALUES(1,1798504189,1,200,118,'');
INSERT INTO uptime VALUES(1,1798504489,1,200,119,'');
INSERT INTO uptime VALUES(1,1798504789,1,200,80,'');
INSERT INTO uptime VALUES(1,1798505089,1,200,81,'');
INSERT INTO uptime VALUES(1,1798505389,1,200,82,'');
INSERT INTO uptime VALUES(1,1798505689,1,200,83,'');
INSERT INTO uptime VALUES(1,1798505989,1,200,84,'');
INSERT INTO uptime VALUES(1,1798506289,1,200,85,'');
INSERT INTO uptime VALUES(1,1798506589,1,200,86,'');
INSERT INTO uptime VALUES(1,1798506889,1,200,87,'');
INSERT INTO uptime VALUES(1,1798507189,1,200,88,'');
INSERT INTO uptime VALUES(1,1798507489,1,200,89,'');
INSERT INTO uptime VALUES(1,1798507789,1,200,90,'');
INSERT INTO uptime VALUES(1,1798508089,1,200,91,'');
INSERT INTO uptime VALUES(1,1798508389,1,200,92,'');
INSERT INTO uptime VALUES(1,1798508689,1,200,93,'');
INSERT INTO uptime VALUES(1,1798508989,1,200,94,'');
INSERT INTO uptime VALUES(1,1798509289,1,200,95,'');
INSERT INTO uptime VALUES(1,1798509589,1,200,96,'');
INSERT INTO uptime VALUES(1,1798509889,1,200,97,'');
INSERT INTO uptime VALUES(1,1798510189,1,200,98,'');
INSERT INTO uptime VALUES(1,1798510489,1,200,99,'');
INSERT INTO uptime VALUES(1,1798510789,1,200,100,'');
INSERT INTO uptime VALUES(1,1798511089,1,200,101,'');
INSERT INTO uptime VALUES(1,1798511389,1,200,102,'');
INSERT INTO uptime VALUES(1,1798511689,1,200,103,'');
INSERT INTO uptime VALUES(1,1798511989,1,200,104,'');
INSERT INTO uptime VALUES(1,1798512289,1,200,105,'');
INSERT INTO uptime VALUES(1,1798512589,1,200,106,'');
INSERT INTO uptime VALUES(1,1798512889,1,200,107,'');
INSERT INTO uptime VALUES(1,1798513189,1,200,108,'');
INSERT INTO uptime VALUES(1,1798513489,1,200,109,'');
INSERT INTO uptime VALUES(1,1798513789,1,200,110,'');
INSERT INTO uptime VALUES(1,1798514089,1,200,111,'');
INSERT INTO uptime VALUES(1,1798514389,1,200,112,'');
INSERT INTO uptime VALUES(1,1798514689,1,200,113,'');
INSERT INTO uptime VALUES(1,1798514989,1,200,114,'');
INSERT INTO uptime VALUES(1,1798515289,1,200,115,'');
INSERT INTO uptime VALUES(1,1798515589,1,200,116,'');
INSERT INTO uptime VALUES(1,1798515889,1,200,117,'');
INSERT INTO uptime VALUES(1,1798516189,1,200,118,'');
INSERT INTO uptime VALUES(1,1798516489,1,200,119,'');
INSERT INTO uptime VALUES(1,1798516789,1,200,80,'');
INSERT INTO uptime VALUES(1,1798517089,1,200,81,'');
INSERT INTO uptime VALUES(1,1798517389,1,200,82,'');
INSERT INTO uptime VALUES(1,1798517689,1,200,83,'');
INSERT INTO uptime VALUES(1,1798517989,1,200,84,'');
INSERT INTO uptime VALUES(1,1798518289,1,200,85,'');
INSERT INTO uptime VALUES(1,1798518589,1,200,86,'');
INSERT INTO uptime VALUES(1,1798518889,1,200,87,'');
INSERT INTO uptime VALUES(1,1798519189,1,200,88,'');
INSERT INTO uptime VALUES(1,1798519489,1,200,89,'');
INSERT INTO uptime VALUES(1,1798519789,1,200,90,'');
INSERT INTO uptime VALUES(1,1798520089,1,200,91,'');
INSERT INTO uptime VALUES(1,1798520389,1,200,92,'');
INSERT INTO uptime VALUES(1,1798520689,1,200,93,'');
INSERT INTO uptime VALUES(1,1798520989,1,200,94,'');
INSERT INTO uptime VALUES(1,1798521289,1,200,95,'');
INSERT INTO uptime VALUES(1,1798521589,1,200,96,'');
INSERT INTO uptime VALUES(1,1798521889,1,200,97,'');
INSERT INTO uptime VALUES(1,1798522189,1,200,98,'');
INSERT INTO uptime VALUES(1,1798522489,1,200,99,'');
INSERT INTO uptime VALUES(1,1798522789,1,200,100,'');
INSERT INTO uptime VALUES(1,1798523089,1,200,101,'');
INSERT INTO uptime VALUES(1,1798523389,1,200,102,'');
INSERT INTO uptime VALUES(1,1798523689,1,200,103,'');
INSERT INTO uptime VALUES(1,1798523989,1,200,104,'');
INSERT INTO uptime VALUES(1,1798524289,1,200,105,'');
INSERT INTO uptime VALUES(1,1798524589,1,200,106,'');
INSERT INTO uptime VALUES(1,1798524889,1,200,107,'');
INSERT INTO uptime VALUES(1,1798525189,1,200,108,'');
INSERT INTO uptime VALUES(1,1798525489,1,200,109,'');
INSERT INTO uptime VALUES(1,1798525789,1,200,110,'');
INSERT INTO uptime VALUES(1,1798526089,1,200,111,'');
INSERT INTO uptime VALUES(1,1798526389,1,200,112,'');
INSERT INTO uptime VALUES(1,1798526689,1,200,113,'');
INSERT INTO uptime VALUES(1,1798526989,1,200,114,'');
INSERT INTO uptime VALUES(1,1798527289,1,200,115,'');
INSERT INTO uptime VALUES(1,1798527589,1,200,116,'');
INSERT INTO uptime VALUES(1,1798527889,1,200,117,'');
INSERT INTO uptime VALUES(1,1798528189,1,200,118,'');
INSERT INTO uptime VALUES(1,1798528489,1,200,119,'');
INSERT INTO uptime VALUES(1,1798528789,1,200,80,'');
INSERT INTO uptime VALUES(1,1798529089,1,200,81,'');
INSERT INTO uptime VALUES(1,1798529389,1,200,82,'');
INSERT INTO uptime VALUES(1,1798529689,1,200,83,'');
INSERT INTO uptime VALUES(1,1798529989,1,200,84,'');
INSERT INTO uptime VALUES(1,1798530289,1,200,85,'');
INSERT INTO uptime VALUES(1,1798530589,1,200,86,'');
INSERT INTO uptime VALUES(1,1798530889,1,200,87,'');
INSERT INTO uptime VALUES(1,1798531189,1,200,88,'');
INSERT INTO uptime VALUES(1,1798531489,1,200,89,'');
INSERT INTO uptime VALUES(1,1798531789,1,200,90,'');
INSERT INTO uptime VALUES(1,1798532089,1,200,91,'');
INSERT INTO uptime VALUES(1,1798532389,1,200,92,'');
INSERT INTO uptime VALUES(1,1798532689,1,200,93,'');
INSERT INTO uptime VALUES(1,1798532989,1,200,94,'');
INSERT INTO uptime VALUES(1,1798533289,1,200,95,'');
INSERT INTO uptime VALUES(3,1798360789,1,200,80,'');
INSERT INTO uptime VALUES(3,1798361689,1,200,83,'');
INSERT INTO uptime VALUES(3,1798362589,1,200,86,'');
INSERT INTO uptime VALUES(3,1798363489,1,200,89,'');
INSERT INTO uptime VALUES(3,1798364389,1,200,92,'');
INSERT INTO uptime VALUES(3,1798365289,1,200,95,'');
INSERT INTO uptime VALUES(3,1798366189,1,200,98,'');
INSERT INTO uptime VALUES(3,1798367089,1,200,101,'');
INSERT INTO uptime VALUES(3,1798367989,1,200,104,'');
INSERT INTO uptime VALUES(3,1798368889,1,200,107,'');
INSERT INTO uptime VALUES(3,1798369789,1,200,110,'');
INSERT INTO uptime VALUES(3,1798370689,1,200,113,'');
INSERT INTO uptime VALUES(3,1798371589,1,200,116,'');
INSERT INTO uptime VALUES(3,1798372489,1,200,119,'');
INSERT INTO uptime VALUES(3,1798373389,1,200,82,'');
INSERT INTO uptime VALUES(3,1798374289,1,200,85,'');
INSERT INTO uptime VALUES(3,1798375189,1,200,88,'');
INSERT INTO uptime VALUES(3,1798376089,1,200,91,'');
INSERT INTO uptime VALUES(3,1798376989,1,200,94,'');
INSERT INTO uptime VALUES(3,1798377889,1,200,97,'');
INSERT INTO uptime VALUES(3,1798378789,1,200,100,'');
INSERT INTO uptime VALUES(3,1798379689,1,200,103,'');
INSERT INTO uptime VALUES(3,1798380589,1,200,106,'');
INSERT INTO uptime VALUES(3,1798381489,1,200,109,'');
INSERT INTO uptime VALUES(3,1798382389,1,200,112,'');
INSERT INTO uptime VALUES(3,1798383289,1,200,115,'');
INSERT INTO uptime VALUES(3,1798384189,1,200,118,'');
INSERT INTO uptime VALUES(3,1798385089,1,200,81,'');
INSERT INTO uptime VALUES(3,1798385989,1,200,84,'');
INSERT INTO uptime VALUES(3,1798386889,1,200,87,'');
INSERT INTO uptime VALUES(3,1798387789,1,200,90,'');
INSERT INTO uptime VALUES(3,1798388689,1,200,93,'');
INSERT INTO uptime VALUES(3,1798389589,1,200,96,'');
INSERT INTO uptime VALUES(3,1798390489,1,200,99,'');
INSERT INTO uptime VALUES(3,1798391389,1,200,102,'');
INSERT INTO uptime VALUES(3,1798392289,1,200,105,'');
INSERT INTO uptime VALUES(3,1798393189,1,200,108,'');
INSERT INTO uptime VALUES(3,1798394089,1,200,111,'');
INSERT INTO uptime VALUES(3,1798394989,1,200,114,'');
INSERT INTO uptime VALUES(3,1798395889,1,200,117,'');
INSERT INTO uptime VALUES(3,1798396789,1,200,80,'');
INSERT INTO uptime VALUES(3,1798397689,1,200,83,'');
INSERT INTO uptime VALUES(3,1798398589,1,200,86,'');
INSERT INTO uptime VALUES(3,1798399489,1,200,89,'');
INSERT INTO uptime VALUES(3,1798400389,1,200,92,'');
INSERT INTO uptime VALUES(3,1798401289,1,200,95,'');
INSERT INTO uptime VALUES(3,1798402189,1,200,98,'');
INSERT INTO uptime VALUES(3,1798403089,1,200,101,'');
INSERT INTO uptime VALUES(3,1798403989,1,200,104,'');
INSERT INTO uptime VALUES(3,1798404889,1,200,107,'');
INSERT INTO uptime VALUES(3,1798405789,1,200,110,'');
INSERT INTO uptime VALUES(3,1798406689,1,200,113,'');
INSERT INTO uptime VALUES(3,1798407589,1,200,116,'');
INSERT INTO uptime VALUES(3,1798408489,1,200,119,'');
INSERT INTO uptime VALUES(3,1798409389,1,200,82,'');
INSERT INTO uptime VALUES(3,1798410289,1,200,85,'');
INSERT INTO uptime VALUES(3,1798411189,1,200,88,'');
INSERT INTO uptime VALUES(3,1798412090,1,200,91,'');
INSERT INTO uptime VALUES(3,1798412990,1,200,94,'');
INSERT INTO uptime VALUES(3,1798413890,1,200,97,'');
INSERT INTO uptime VALUES(3,1798414790,1,200,100,'');
INSERT INTO uptime VALUES(3,1798415690,1,200,103,'');
INSERT INTO uptime VALUES(3,1798416590,1,200,106,'');
INSERT INTO uptime VALUES(3,1798417490,1,200,109,'');
INSERT INTO uptime VALUES(3,1798418390,1,200,112,'');
INSERT INTO uptime VALUES(3,1798419290,1,200,115,'');
INSERT INTO uptime VALUES(3,1798420190,1,200,118,'');
INSERT INTO uptime VALUES(3,1798421090,1,200,81,'');
INSERT INTO uptime VALUES(3,1798421990,1,200,84,'');
INSERT INTO uptime VALUES(3,1798422890,1,200,87,'');
INSERT INTO uptime VALUES(3,1798423790,1,200,90,'');
INSERT INTO uptime VALUES(3,1798424690,1,200,93,'');
INSERT INTO uptime VALUES(3,1798425590,1,200,96,'');
INSERT INTO uptime VALUES(3,1798426490,1,200,99,'');
INSERT INTO uptime VALUES(3,1798427390,1,200,102,'');
INSERT INTO uptime VALUES(3,1798428290,1,200,105,'');
INSERT INTO uptime VALUES(3,1798429190,1,200,108,'');
INSERT INTO uptime VALUES(3,1798430090,1,200,111,'');
INSERT INTO uptime VALUES(3,1798430990,1,200,114,'');
INSERT INTO uptime VALUES(3,1798431890,1,200,117,'');
INSERT INTO uptime VALUES(3,1798432790,1,200,80,'');
INSERT INTO uptime VALUES(3,1798433690,1,200,83,'');
INSERT INTO uptime VALUES(3,1798434590,1,200,86,'');
INSERT INTO uptime VALUES(3,1798435490,1,200,89,'');
INSERT INTO uptime VALUES(3,1798436390,1,200,92,'');
INSERT INTO uptime VALUES(3,1798437290,1,200,95,'');
INSERT INTO uptime VALUES(3,1798438190,1,200,98,'');
INSERT INTO uptime VALUES(3,1798439090,1,200,101,'');
INSERT INTO uptime VALUES(3,1798439990,1,200,104,'');
INSERT INTO uptime VALUES(3,1798440890,1,200,107,'');
INSERT INTO uptime VALUES(3,1798441790,1,200,110,'');
INSERT INTO uptime VALUES(3,1798442690,1,200,113,'');
INSERT INTO uptime VALUES(3,1798443590,1,200,116,'');
INSERT INTO uptime VALUES(3,1798444490,1,200,119,'');
INSERT INTO uptime VALUES(3,1798445390,1,200,82,'');
INSERT INTO uptime VALUES(3,1798446290,1,200,85,'');
INSERT INTO uptime VALUES(3,1798447190,1,200,88,'');
INSERT INTO uptime VALUES(3,1798448090,1,200,91,'');
INSERT INTO uptime VALUES(3,1798448990,1,200,94,'');
INSERT INTO uptime VALUES(3,1798449890,1,200,97,'');
INSERT INTO uptime VALUES(3,1798450790,1,200,100,'');
INSERT INTO uptime VALUES(3,1798451690,1,200,103,'');
INSERT INTO uptime VALUES(3,1798452590,1,200,106,'');
INSERT INTO uptime VALUES(3,1798453490,1,200,109,'');
INSERT INTO uptime VALUES(3,1798454390,1,200,112,'');
INSERT INTO uptime VALUES(3,1798455290,1,200,115,'');
INSERT INTO uptime VALUES(3,1798456190,1,200,118,'');
INSERT INTO uptime VALUES(3,1798457090,1,200,81,'');
INSERT INTO uptime VALUES(3,1798457990,1,200,84,'');
INSERT INTO uptime VALUES(3,1798458890,1,200,87,'');
INSERT INTO uptime VALUES(3,1798459790,1,200,90,'');
INSERT INTO uptime VALUES(3,1798460690,1,200,93,'');
INSERT INTO uptime VALUES(3,1798461590,1,200,96,'');
INSERT INTO uptime VALUES(3,1798462490,1,200,99,'');
INSERT INTO uptime VALUES(3,1798463390,1,200,102,'');
INSERT INTO uptime VALUES(3,1798464290,1,200,105,'');
INSERT INTO uptime VALUES(3,1798465190,1,200,108,'');
INSERT INTO uptime VALUES(3,1798466090,1,200,111,'');
INSERT INTO uptime VALUES(3,1798466990,1,200,114,'');
INSERT INTO uptime VALUES(3,1798467890,1,200,117,'');
INSERT INTO uptime VALUES(3,1798468790,1,200,80,'');
INSERT INTO uptime VALUES(3,1798469690,1,200,83,'');
INSERT INTO uptime VALUES(3,1798470590,1,200,86,'');
INSERT INTO uptime VALUES(3,1798471490,1,200,89,'');
INSERT INTO uptime VALUES(3,1798472390,1,200,92,'');
INSERT INTO uptime VALUES(3,1798473290,1,200,95,'');
INSERT INTO uptime VALUES(3,1798474190,1,200,98,'');
INSERT INTO uptime VALUES(3,1798475090,1,200,101,'');
INSERT INTO uptime VALUES(3,1798475990,1,200,104,'');
INSERT INTO uptime VALUES(3,1798476890,1,200,107,'');
INSERT INTO uptime VALUES(3,1798477790,1,200,110,'');
INSERT INTO uptime VALUES(3,1798478690,1,200,113,'');
INSERT INTO uptime VALUES(3,1798479590,1,200,116,'');
INSERT INTO uptime VALUES(3,1798480490,1,200,119,'');
INSERT INTO uptime VALUES(3,1798481390,1,200,82,'');
INSERT INTO uptime VALUES(3,1798482290,1,200,85,'');
INSERT INTO uptime VALUES(3,1798483190,1,200,88,'');
INSERT INTO uptime VALUES(3,1798484090,1,200,91,'');
INSERT INTO uptime VALUES(3,1798484990,1,200,94,'');
INSERT INTO uptime VALUES(3,1798485890,1,200,97,'');
INSERT INTO uptime VALUES(3,1798486790,1,200,100,'');
INSERT INTO uptime VALUES(3,1798487690,1,200,103,'');
INSERT INTO uptime VALUES(3,1798488590,1,200,106,'');
INSERT INTO uptime VALUES(3,1798489490,1,200,109,'');
INSERT INTO uptime VALUES(3,1798490390,1,200,112,'');
INSERT INTO uptime VALUES(3,1798491290,1,200,115,'');
INSERT INTO uptime VALUES(3,1798492190,1,200,118,'');
INSERT INTO uptime VALUES(3,1798493090,1,200,81,'');
INSERT INTO uptime VALUES(3,1798493990,1,200,84,'');
INSERT INTO uptime VALUES(3,1798494890,1,200,87,'');
INSERT INTO uptime VALUES(3,1798495790,1,200,90,'');
INSERT INTO uptime VALUES(3,1798496690,1,200,93,'');
INSERT INTO uptime VALUES(3,1798497590,1,200,96,'');
INSERT INTO uptime VALUES(3,1798498490,1,200,99,'');
INSERT INTO uptime VALUES(3,1798499390,1,200,102,'');
INSERT INTO uptime VALUES(3,1798500290,1,200,105,'');
INSERT INTO uptime VALUES(3,1798501190,1,200,108,'');
INSERT INTO uptime VALUES(3,1798502090,1,200,111,'');
INSERT INTO uptime VALUES(3,1798502990,1,200,114,'');
INSERT INTO uptime VALUES(3,1798503890,1,200,117,'');
INSERT INTO uptime VALUES(3,1798504790,1,200,80,'');
INSERT INTO uptime VALUES(3,1798505690,1,200,83,'');
INSERT INTO uptime VALUES(3,1798506590,1,200,86,'');
INSERT INTO uptime VALUES(3,1798507490,1,200,89,'');
INSERT INTO uptime VALUES(3,1798508390,1,200,92,'');
INSERT INTO uptime VALUES(3,1798509290,1,200,95,'');
INSERT INTO uptime VALUES(3,1798510190,1,200,98,'');
INSERT INTO uptime VALUES(3,1798511090,1,200,101,'');
INSERT INTO uptime VALUES(3,1798511990,1,200,104,'');
INSERT INTO uptime VALUES(3,1798512890,1,200,107,'');
INSERT INTO uptime VALUES(3,1798513790,1,200,110,'');
INSERT INTO uptime VALUES(3,1798514690,1,200,113,'');
INSERT INTO uptime VALUES(3,1798515590,1,200,116,'');
INSERT INTO uptime VALUES(3,1798516490,1,200,119,'');
INSERT INTO uptime VALUES(3,1798517390,1,200,82,'');
INSERT INTO uptime VALUES(3,1798518290,1,200,85,'');
INSERT INTO uptime VALUES(3,1798519190,1,200,88,'');
INSERT INTO uptime VALUES(3,1798520090,1,200,91,'');
INSERT INTO uptime VALUES(3,1798520990,1,200,94,'');
INSERT INTO uptime VALUES(3,1798521890,1,200,97,'');
INSERT INTO uptime VALUES(3,1798522790,1,200,100,'');
INSERT INTO uptime VALUES(3,1798523690,1,200,103,'');
INSERT INTO uptime VALUES(3,1798524590,1,200,106,'');
INSERT INTO uptime VALUES(3,1798525490,1,200,109,'');
INSERT INTO uptime VALUES(3,1798526390,1,200,112,'');
INSERT INTO uptime VALUES(3,1798527290,1,200,115,'');
INSERT INTO uptime VALUES(3,1798528190,1,200,118,'');
INSERT INTO uptime VALUES(3,1798529090,1,200,81,'');
INSERT INTO uptime VALUES(3,1798529990,1,200,84,'');
INSERT INTO uptime VALUES(3,1798530890,1,200,87,'');
INSERT INTO uptime VALUES(3,1798531790,1,200,90,'');
INSERT INTO uptime VALUES(3,1798532690,1,200,93,'');
INSERT INTO uptime VALUES(4,1798360790,1,200,80,'');
INSERT INTO uptime VALUES(4,1798361690,1,200,83,'');
INSERT INTO uptime VALUES(4,1798362590,1,200,86,'');
INSERT INTO uptime VALUES(4,1798363490,1,200,89,'');
INSERT INTO uptime VALUES(4,1798364390,1,200,92,'');
INSERT INTO uptime VALUES(4,1798365290,1,200,95,'');
INSERT INTO uptime VALUES(4,1798366190,1,200,98,'');
INSERT INTO uptime VALUES(4,1798367090,1,200,101,'');
INSERT INTO uptime VALUES(4,1798367990,1,200,104,'');
INSERT INTO uptime VALUES(4,1798368890,1,200,107,'');
INSERT INTO uptime VALUES(4,1798369790,1,200,110,'');
INSERT INTO uptime VALUES(4,1798370690,1,200,113,'');
INSERT INTO uptime VALUES(4,1798371590,1,200,116,'');
INSERT INTO uptime VALUES(4,1798372490,1,200,119,'');
INSERT INTO uptime VALUES(4,1798373390,1,200,82,'');
INSERT INTO uptime VALUES(4,1798374290,1,200,85,'');
INSERT INTO uptime VALUES(4,1798375190,1,200,88,'');
INSERT INTO uptime VALUES(4,1798376090,1,200,91,'');
INSERT INTO uptime VALUES(4,1798376990,1,200,94,'');
INSERT INTO uptime VALUES(4,1798377890,1,200,97,'');
INSERT INTO uptime VALUES(4,1798378790,1,200,100,'');
INSERT INTO uptime VALUES(4,1798379690,1,200,103,'');
INSERT INTO uptime VALUES(4,1798380590,1,200,106,'');
INSERT INTO uptime VALUES(4,1798381490,1,200,109,'');
INSERT INTO uptime VALUES(4,1798382390,1,200,112,'');
INSERT INTO uptime VALUES(4,1798383290,1,200,115,'');
INSERT INTO uptime VALUES(4,1798384190,1,200,118,'');
INSERT INTO uptime VALUES(4,1798385090,1,200,81,'');
INSERT INTO uptime VALUES(4,1798385990,1,200,84,'');
INSERT INTO uptime VALUES(4,1798386890,1,200,87,'');
INSERT INTO uptime VALUES(4,1798387790,1,200,90,'');
INSERT INTO uptime VALUES(4,1798388690,1,200,93,'');
INSERT INTO uptime VALUES(4,1798389590,1,200,96,'');
INSERT INTO uptime VALUES(4,1798390490,1,200,99,'');
INSERT INTO uptime VALUES(4,1798391390,1,200,102,'');
INSERT INTO uptime VALUES(4,1798392290,1,200,105,'');
INSERT INTO uptime VALUES(4,1798393190,1,200,108,'');
INSERT INTO uptime VALUES(4,1798394090,1,200,111,'');
INSERT INTO uptime VALUES(4,1798394990,1,200,114,'');
INSERT INTO uptime VALUES(4,1798395890,1,200,117,'');
INSERT INTO uptime VALUES(4,1798396790,1,200,80,'');
INSERT INTO uptime VALUES(4,1798397690,1,200,83,'');
INSERT INTO uptime VALUES(4,1798398590,1,200,86,'');
INSERT INTO uptime VALUES(4,1798399490,1,200,89,'');
INSERT INTO uptime VALUES(4,1798400390,1,200,92,'');
INSERT INTO uptime VALUES(4,1798401290,1,200,95,'');
INSERT INTO uptime VALUES(4,1798402190,1,200,98,'');
INSERT INTO uptime VALUES(4,1798403090,1,200,101,'');
INSERT INTO uptime VALUES(4,1798403990,1,200,104,'');
INSERT INTO uptime VALUES(4,1798404890,1,200,107,'');
INSERT INTO uptime VALUES(4,1798405790,1,200,110,'');
INSERT INTO uptime VALUES(4,1798406690,1,200,113,'');
INSERT INTO uptime VALUES(4,1798407590,1,200,116,'');
INSERT INTO uptime VALUES(4,1798408490,1,200,119,'');
INSERT INTO uptime VALUES(4,1798409390,1,200,82,'');
INSERT INTO uptime VALUES(4,1798410290,1,200,85,'');
INSERT INTO uptime VALUES(4,1798411190,1,200,88,'');
INSERT INTO uptime VALUES(4,1798412090,1,200,91,'');
INSERT INTO uptime VALUES(4,1798412990,1,200,94,'');
INSERT INTO uptime VALUES(4,1798413890,1,200,97,'');
INSERT INTO uptime VALUES(4,1798414790,1,200,100,'');
INSERT INTO uptime VALUES(4,1798415690,1,200,103,'');
INSERT INTO uptime VALUES(4,1798416590,1,200,106,'');
INSERT INTO uptime VALUES(4,1798417490,1,200,109,'');
INSERT INTO uptime VALUES(4,1798418390,1,200,112,'');
INSERT INTO uptime VALUES(4,1798419290,1,200,115,'');
INSERT INTO uptime VALUES(4,1798420190,1,200,118,'');
INSERT INTO uptime VALUES(4,1798421090,1,200,81,'');
INSERT INTO uptime VALUES(4,1798421990,1,200,84,'');
INSERT INTO uptime VALUES(4,1798422890,1,200,87,'');
INSERT INTO uptime VALUES(4,1798423790,1,200,90,'');
INSERT INTO uptime VALUES(4,1798424690,1,200,93,'');
INSERT INTO uptime VALUES(4,1798425590,1,200,96,'');
INSERT INTO uptime VALUES(4,1798426490,1,200,99,'');
INSERT INTO uptime VALUES(4,1798427390,1,200,102,'');
INSERT INTO uptime VALUES(4,1798428290,1,200,105,'');
INSERT INTO uptime VALUES(4,1798429190,1,200,108,'');
INSERT INTO uptime VALUES(4,1798430090,1,200,111,'');
INSERT INTO uptime VALUES(4,1798430990,1,200,114,'');
INSERT INTO uptime VALUES(4,1798431890,1,200,117,'');
INSERT INTO uptime VALUES(4,1798432790,1,200,80,'');
INSERT INTO uptime VALUES(4,1798433690,1,200,83,'');
INSERT INTO uptime VALUES(4,1798434590,1,200,86,'');
INSERT INTO uptime VALUES(4,1798435490,1,200,89,'');
INSERT INTO uptime VALUES(4,1798436390,1,200,92,'');
INSERT INTO uptime VALUES(4,1798437290,1,200,95,'');
INSERT INTO uptime VALUES(4,1798438190,1,200,98,'');
INSERT INTO uptime VALUES(4,1798439090,1,200,101,'');
INSERT INTO uptime VALUES(4,1798439990,1,200,104,'');
INSERT INTO uptime VALUES(4,1798440890,1,200,107,'');
INSERT INTO uptime VALUES(4,1798441790,1,200,110,'');
INSERT INTO uptime VALUES(4,1798442690,1,200,113,'');
INSERT INTO uptime VALUES(4,1798443590,1,200,116,'');
INSERT INTO uptime VALUES(4,1798444490,1,200,119,'');
INSERT INTO uptime VALUES(4,1798445390,1,200,82,'');
INSERT INTO uptime VALUES(4,1798446290,1,200,85,'');
INSERT INTO uptime VALUES(4,1798447190,1,200,88,'');
INSERT INTO uptime VALUES(4,1798448090,1,200,91,'');
INSERT INTO uptime VALUES(4,1798448990,1,200,94,'');
INSERT INTO uptime VALUES(4,1798449890,1,200,97,'');
INSERT INTO uptime VALUES(4,1798450790,1,200,100,'');
INSERT INTO uptime VALUES(4,1798451690,1,200,103,'');
INSERT INTO uptime VALUES(4,1798452590,1,200,106,'');
INSERT INTO uptime VALUES(4,1798453490,1,200,109,'');
INSERT INTO uptime VALUES(4,1798454390,1,200,112,'');
INSERT INTO uptime VALUES(4,1798455290,1,200,115,'');
INSERT INTO uptime VALUES(4,1798456190,1,200,118,'');
INSERT INTO uptime VALUES(4,1798457090,1,200,81,'');
INSERT INTO uptime VALUES(4,1798457990,1,200,84,'');
INSERT INTO uptime VALUES(4,1798458890,1,200,87,'');
INSERT INTO uptime VALUES(4,1798459790,1,200,90,'');
INSERT INTO uptime VALUES(4,1798460690,1,200,93,'');
INSERT INTO uptime VALUES(4,1798461590,1,200,96,'');
INSERT INTO uptime VALUES(4,1798462490,1,200,99,'');
INSERT INTO uptime VALUES(4,1798463390,1,200,102,'');
INSERT INTO uptime VALUES(4,1798464290,1,200,105,'');
INSERT INTO uptime VALUES(4,1798465190,1,200,108,'');
INSERT INTO uptime VALUES(4,1798466090,1,200,111,'');
INSERT INTO uptime VALUES(4,1798466990,1,200,114,'');
INSERT INTO uptime VALUES(4,1798467890,1,200,117,'');
INSERT INTO uptime VALUES(4,1798468790,1,200,80,'');
INSERT INTO uptime VALUES(4,1798469690,1,200,83,'');
INSERT INTO uptime VALUES(4,1798470590,1,200,86,'');
INSERT INTO uptime VALUES(4,1798471490,1,200,89,'');
INSERT INTO uptime VALUES(4,1798472390,1,200,92,'');
INSERT INTO uptime VALUES(4,1798473290,1,200,95,'');
INSERT INTO uptime VALUES(4,1798474190,1,200,98,'');
INSERT INTO uptime VALUES(4,1798475090,1,200,101,'');
INSERT INTO uptime VALUES(4,1798475990,1,200,104,'');
INSERT INTO uptime VALUES(4,1798476890,1,200,107,'');
INSERT INTO uptime VALUES(4,1798477790,1,200,110,'');
INSERT INTO uptime VALUES(4,1798478690,1,200,113,'');
INSERT INTO uptime VALUES(4,1798479590,1,200,116,'');
INSERT INTO uptime VALUES(4,1798480490,1,200,119,'');
INSERT INTO uptime VALUES(4,1798481390,1,200,82,'');
INSERT INTO uptime VALUES(4,1798482290,1,200,85,'');
INSERT INTO uptime VALUES(4,1798483190,1,200,88,'');
INSERT INTO uptime VALUES(4,1798484090,1,200,91,'');
INSERT INTO uptime VALUES(4,1798484990,1,200,94,'');
INSERT INTO uptime VALUES(4,1798485890,1,200,97,'');
INSERT INTO uptime VALUES(4,1798486790,1,200,100,'');
INSERT INTO uptime VALUES(4,1798487690,1,200,103,'');
INSERT INTO uptime VALUES(4,1798488590,1,200,106,'');
INSERT INTO uptime VALUES(4,1798489490,1,200,109,'');
INSERT INTO uptime VALUES(4,1798490390,1,200,112,'');
INSERT INTO uptime VALUES(4,1798491290,1,200,115,'');
INSERT INTO uptime VALUES(4,1798492190,1,200,118,'');
INSERT INTO uptime VALUES(4,1798493090,1,200,81,'');
INSERT INTO uptime VALUES(4,1798493990,1,200,84,'');
INSERT INTO uptime VALUES(4,1798494890,1,200,87,'');
INSERT INTO uptime VALUES(4,1798495790,1,200,90,'');
INSERT INTO uptime VALUES(4,1798496690,1,200,93,'');
INSERT INTO uptime VALUES(4,1798497590,1,200,96,'');
INSERT INTO uptime VALUES(4,1798498490,1,200,99,'');
INSERT INTO uptime VALUES(4,1798499390,1,200,102,'');
INSERT INTO uptime VALUES(4,1798500290,1,200,105,'');
INSERT INTO uptime VALUES(4,1798501190,1,200,108,'');
INSERT INTO uptime VALUES(4,1798502090,1,200,111,'');
INSERT INTO uptime VALUES(4,1798502990,1,200,114,'');
INSERT INTO uptime VALUES(4,1798503890,1,200,117,'');
INSERT INTO uptime VALUES(4,1798504790,1,200,80,'');
INSERT INTO uptime VALUES(4,1798505690,1,200,83,'');
INSERT INTO uptime VALUES(4,1798506590,1,200,86,'');
INSERT INTO uptime VALUES(4,1798507490,1,200,89,'');
INSERT INTO uptime VALUES(4,1798508390,1,200,92,'');
INSERT INTO uptime VALUES(4,1798509290,1,200,95,'');
INSERT INTO uptime VALUES(4,1798510190,1,200,98,'');
INSERT INTO uptime VALUES(4,1798511090,1,200,101,'');
INSERT INTO uptime VALUES(4,1798511990,1,200,104,'');
INSERT INTO uptime VALUES(4,1798512890,1,200,107,'');
INSERT INTO uptime VALUES(4,1798513790,1,200,110,'');
INSERT INTO uptime VALUES(4,1798514690,1,200,113,'');
INSERT INTO uptime VALUES(4,1798515590,1,200,116,'');
INSERT INTO uptime VALUES(4,1798516490,1,200,119,'');
INSERT INTO uptime VALUES(4,1798517390,1,200,82,'');
INSERT INTO uptime VALUES(4,1798518290,1,200,85,'');
INSERT INTO uptime VALUES(4,1798519190,1,200,88,'');
INSERT INTO uptime VALUES(4,1798520090,1,200,91,'');
INSERT INTO uptime VALUES(4,1798520990,1,200,94,'');
INSERT INTO uptime VALUES(4,1798521890,1,200,97,'');
INSERT INTO uptime VALUES(4,1798522790,1,200,100,'');
INSERT INTO uptime VALUES(4,1798523690,1,200,103,'');
INSERT INTO uptime VALUES(4,1798524590,1,200,106,'');
INSERT INTO uptime VALUES(4,1798525490,1,200,109,'');
INSERT INTO uptime VALUES(4,1798526390,1,200,112,'');
INSERT INTO uptime VALUES(4,1798527290,1,200,115,'');
INSERT INTO uptime VALUES(4,1798528190,1,200,118,'');
INSERT INTO uptime VALUES(4,1798529090,0,503,81,'The home page answered 503.');
INSERT INTO uptime VALUES(4,1798529990,0,503,84,'The home page answered 503.');
INSERT INTO uptime VALUES(4,1798530890,0,503,87,'The home page answered 503.');
INSERT INTO uptime VALUES(4,1798531790,0,503,90,'The home page answered 503.');
INSERT INTO uptime VALUES(4,1798532690,0,503,93,'The home page answered 503.');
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
INSERT INTO monitors VALUES(1,1799311190,'corner-bakery.example',1815813590,'',1798533581,'{"at":1798533590,"cls":"0.01","lcp":"1.9 s","score":91,"tbt":"40 ms"}',1798533590);
INSERT INTO monitors VALUES(2,NULL,NULL,NULL,'A local address: there''s no domain to renew and PageSpeed can''t reach it.',1798533582,NULL,NULL);
INSERT INTO monitors VALUES(3,NULL,NULL,NULL,'A local address: there''s no domain to renew and PageSpeed can''t reach it.',1798533584,NULL,NULL);
INSERT INTO monitors VALUES(4,NULL,NULL,NULL,'A local address: there''s no domain to renew and PageSpeed can''t reach it.',1798533586,NULL,NULL);
CREATE TABLE clients (
    id       INTEGER PRIMARY KEY,
    name     TEXT NOT NULL UNIQUE COLLATE NOCASE,
    email    TEXT NOT NULL DEFAULT '',
    notes    TEXT NOT NULL DEFAULT '',
    added_at INTEGER NOT NULL DEFAULT (unixepoch())
) STRICT;
INSERT INTO clients VALUES(1,'Corner Bakery Ltd','ana@example.com','Pays yearly.',1798533579);
INSERT INTO clients VALUES(2,'Bo''s Bikes','','Pays yearly.',1798533579);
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
