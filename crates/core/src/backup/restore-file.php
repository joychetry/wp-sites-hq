<?php
/**
 * WP Sites HQ connector: the restore file.
 *
 * restore-begin (begin.php) writes a copy of this file into the site's WordPress folder with the three values below filled
 * in and without the guard. The copy runs without WordPress: a restore replaces WordPress itself. It answers the WP Sites HQ
 * app alone, which knows a secret this file only has the hash of. To everybody else it is not there.
 *
 * Until "switch" nothing of the site changes: files wait as .part files in the working folder, rows in tables of their own.
 * The switch only renames, and keeps what was there, so "undo" is the same steps backwards. What is where on the disk and in
 * the database decides what a step still has to do, so each one can be cut off anywhere and be asked for again, in either
 * direction. The journal says where to go on and which way it was going.
 *
 * For a site that is down the app fills in the file itself, and a person puts it into the WordPress folder, where
 * wp-load.php is or was; wp-config.php can be one folder up. Then it works with nothing else there: no WordPress, no
 * wp-content, no tables. WPSHQ_RESTORE_HAND says what the site was like. That comes from a backup, so maybe from a site that
 * was broken into, and is checked value by value (wpshq_restore_hand()).
 *
 * One step runs code of the site, and nothing else here does: what an object cache keeps belongs to the other database after a
 * switch, and only the site's own wp-config.php and object-cache.php know where it is. So before the site opens, and once more
 * before the restore ends, a request of its own loads WordPress as far as its cache (wpshq_restore_clears()). That gives nobody
 * more than the next visit does: the same files run then, as the same user of the server. By then the secret is gone from the
 * request's variables, nothing they print gets into the answer, and if they crash or never end, the site opens without them.
 *
 * Inside WordPress this file only defines functions: the path and database rules here are the ones for reading, too.
 *
 * @package WPSitesHQ\Connector
 */

// phpcs:disable WordPress.WP.AlternativeFunctions -- there is no WordPress here: WP_Filesystem and the wp_* functions don't exist
// phpcs:disable WordPress.PHP.NoSilencedErrors -- files change under a running site; every result is checked
// phpcs:disable WordPress.DB.RestrictedFunctions, WordPress.DB.RestrictedClasses -- no $wpdb here
// phpcs:disable WordPress.Security.EscapeOutput.ExceptionNotEscaped -- codes for the app, sent as JSON
// phpcs:disable Universal.Files.SeparateFunctionsFromOO -- one file that includes nothing

// The plugin's own copy is not there for anybody. In the copy restore-begin writes these lines are left out.
if ( ! defined( 'ABSPATH' ) ) {
	header( 'Cache-Control: no-store' );
	header_remove( 'X-Powered-By' );
	http_response_code( 404 );
	exit;
}

// Filled in by restore-begin. Without them this file answers nothing.
const WPSHQ_RESTORE_SECRET  = ''; // SHA-256 of the secret.
const WPSHQ_RESTORE_EXPIRES = 0;
const WPSHQ_RESTORE_WORK    = ''; // The working folder.

const WPSHQ_RESTORE_HAND = ''; // Filled in by the app for a site that is down: base64 of what it knows of the site.

// Wrong secrets until the file deletes itself.
const WPSHQ_RESTORE_TRIES = 20;
// The most one request may bring, as JSON.
const WPSHQ_RESTORE_BODY = 8388608;

// How a session has to be set up to load the rows and structures as they were read, one statement each.
const WPSHQ_BACKUP_SESSION = array(
	'SET NAMES utf8mb4',
	"SET SESSION sql_mode='NO_AUTO_VALUE_ON_ZERO,ALLOW_INVALID_DATES', time_zone='+00:00', foreign_key_checks=0, unique_checks=0",
);
/**
 * A folder's real path without a trailing slash and with "/" between its parts; null when it is not there.
 *
 * @param string $dir Folder.
 * @return string|null
 */
function wpshq_backup_real( $dir ) {
	$real = realpath( $dir );
	return false === $real ? null : rtrim( str_replace( DIRECTORY_SEPARATOR, '/', $real ), '/' );
}

/**
 * Whether $path is $dir or inside it (both from wpshq_backup_real()).
 *
 * @param string $path Path.
 * @param string $dir  Folder.
 * @return bool
 */
function wpshq_backup_inside( $path, $dir ) {
	return str_starts_with( $path . '/', $dir . '/' );
}

/**
 * Why a file or folder is left out of a backup; '' when it belongs in it.
 *
 * @param string $full   Real path of the folder it is in + "/" + its name.
 * @param bool   $is_dir Folder.
 * @param array  $places From wpshq_backup_places().
 * @return string
 */
function wpshq_backup_left_out( $full, $is_dir, $places ) {
	$slash = (int) strrpos( $full, '/' ); // basename() drops bytes that are not letters in the server's locale.
	$name  = substr( $full, $slash + 1 );
	$in    = substr( $full, 0, $slash );
	if ( ! $is_dir ) {
		if ( 'error_log' === $name || 'debug.log' === $name ) {
			return 'log';
		}
		if ( $in === $places['content'] && preg_match( '/^\.ht\.object-cache(\.[\w-]+)?\.sqlite(-(wal2?|shm|journal))?$/D', $name ) ) {
			return 'cache'; // What SQLite Object Cache keeps. Exactly its names: whatever is left out isn't looked at by anybody.
		}
		return preg_match( '/^wpshq-restore-.*\.php$/sD', $name ) ? 'restore' : '';
	}
	if ( isset( $places['left_out'][ $full ] ) ) {
		return $places['left_out'][ $full ];
	}
	if ( 'node_modules' === $name || '.git' === $name ) {
		return ltrim( $name, '.' );
	}
	if ( str_starts_with( $name, 'wpshq-kept-' ) && $in === $places['content'] ) {
		return 'kept_versions';
	}
	if ( str_starts_with( $name, 'wpshq-restore-' ) ) {
		return 'restore';
	}
	if ( str_starts_with( $name, 'backwpup' ) && $in === $places['uploads'] ) {
		return 'other_backups';
	}
	// Another WordPress in a subfolder. Never a folder this site itself runs from, whatever file somebody left in it; and
	// inside wp-content a lone wp-config.php is a plugin's sample, not a site.
	if ( file_exists( $full . '/wp-load.php' ) || ( file_exists( $full . '/wp-config.php' ) && ! wpshq_backup_inside( $full, $places['content'] ) ) ) {
		foreach ( $places['own'] as $own ) {
			if ( wpshq_backup_inside( $own, $full ) ) {
				return '';
			}
		}
		return 'other_site';
	}
	return '';
}

/**
 * A path as it travels. Names that are not UTF-8 go as "b64:<base64>", as does a name that starts with "b64:" itself.
 *
 * @param string $path Path.
 * @return string
 */
function wpshq_backup_path_out( $path ) {
	return str_starts_with( $path, 'b64:' ) || ! preg_match( '//u', $path ) ? 'b64:' . base64_encode( $path ) : $path; // phpcs:ignore WordPress.PHP.DiscouragedPHPFunctions.obfuscation_base64_encode -- JSON cannot carry other bytes
}

/**
 * The path a caller means, or null when it could not be one from the list: nothing is cleaned up or guessed.
 *
 * @param mixed $path As it came.
 * @return string|null
 */
function wpshq_backup_path_in( $path ) {
	if ( ! is_string( $path ) || strlen( $path ) > 8192 ) {
		return null;
	}
	if ( str_starts_with( $path, 'b64:' ) ) {
		$sent = $path;
		$path = (string) base64_decode( substr( $path, 4 ), true ); // phpcs:ignore WordPress.PHP.DiscouragedPHPFunctions.obfuscation_base64_decode -- wpshq_backup_path_out()
		if ( wpshq_backup_path_out( $path ) !== $sent ) {
			return null;
		}
	}
	// On Windows a "\" is a slash and a ":" starts a drive or a stream; elsewhere both are plain letters of a name.
	if ( '' === $path || strlen( $path ) >= 4096 || str_contains( $path, "\0" ) || ( '\\' === DIRECTORY_SEPARATOR && strpbrk( $path, '\\:' ) ) ) {
		return null;
	}
	return array_intersect( explode( '/', $path ), array( '', '.', '..' ) ) ? null : $path;
}

/**
 * Whether a path leads through no link right now. PHP remembers real paths for two minutes, so it is told to forget.
 *
 * @phpstan-impure
 * @param string $full Root + path.
 * @return bool
 */
function wpshq_backup_is_real( $full ) {
	clearstatcache( true );
	return wpshq_backup_real( $full ) === $full;
}

/**
 * Runs $do inside a folder. Once PHP stands in it and it is the right one, a name opened there can't come from elsewhere,
 * whatever somebody swaps for a link on the way to it. PHP built for threads only pretends to change folders, so what is
 * read is checked by its path as well.
 *
 * @param string   $dir Folder (real path).
 * @param callable $do  What to do there.
 * @return mixed What $do returns; null when it can't be entered or is no longer that folder.
 */
function wpshq_backup_in( $dir, $do ) {
	$was = getcwd();
	try {
		if ( ! @chdir( $dir . '/' ) || rtrim( str_replace( DIRECTORY_SEPARATOR, '/', (string) getcwd() ), '/' ) !== $dir ) {
			return null;
		}
		return $do();
	} finally {
		chdir( false === $was ? __DIR__ : $was );
	}
}

/**
 * What is at a path: "file", "dir", "link", "other" (a socket, a pipe, a device) or "" when nothing is.
 *
 * @param array|false $stat lstat().
 * @return string
 */
function wpshq_backup_kind( $stat ) {
	$kinds = array(
		0100000 => 'file',
		0040000 => 'dir',
		0120000 => 'link',
	);
	return $stat ? $kinds[ $stat['mode'] & 0170000 ] ?? 'other' : '';
}

/**
 * Those of some folders that are in none before them: these are listed, the others are found in them.
 *
 * @param array<string, string> $dirs Real paths.
 * @return array<string, string>
 */
function wpshq_backup_outer( $dirs ) {
	$out = array();
	foreach ( $dirs as $id => $dir ) {
		if ( ! array_filter( $out, fn( $root ) => wpshq_backup_inside( $dir, $root ) ) ) {
			$out[ $id ] = $dir;
		}
	}
	return $out;
}

/**
 * Folders with a fixed place that a backup leaves out, real path => why; and the ones WordPress itself uses.
 *
 * @param string   $site    The WordPress folder.
 * @param string   $content wp-content.
 * @param string   $uploads Uploads.
 * @param string   $plugins Plugins.
 * @param string[] $own     All folders the site runs from.
 * @return array{left_out: array<string, string>, own: string[], content: string, uploads: string}
 */
function wpshq_backup_make_places( $site, $content, $uploads, $plugins, $own ) {
	return array(
		'left_out' => array(
			$content . '/cache'                           => 'cache',
			$content . '/upgrade'                         => 'temporary',
			$content . '/upgrade-temp-backup'             => 'temporary',
			$content . '/updraft'                         => 'other_backups',
			$content . '/ai1wm-backups'                   => 'other_backups',
			$content . '/backups-dup-lite'                => 'other_backups',
			$content . '/backups-dup-pro'                 => 'other_backups',
			$content . '/wpvividbackups'                  => 'other_backups',
			$site . '/wp-snapshots'                       => 'other_backups',
			$plugins . '/all-in-one-wp-migration/storage' => 'other_backups',
		),
		'own'      => array_filter( $own ),
		'content'  => $content,
		'uploads'  => $uploads,
	);
}

/**
 * The way from one folder to another: "" for itself, "wp-content", "../app". Names travel as in wpshq_backup_path_out().
 *
 * @param string $from Real path.
 * @param string $to   Real path.
 * @return string The whole path when there is no way, as between two drives.
 */
function wpshq_backup_from( $from, $to ) {
	$up = '';
	while ( ! wpshq_backup_inside( $to, $from ) ) {
		$slash = strrpos( $from, '/' );
		if ( false === $slash ) {
			return $to;
		}
		$from = substr( $from, 0, $slash );
		$up  .= '../';
	}
	return $to === $from ? rtrim( $up, '/' ) : $up . wpshq_backup_path_out( substr( $to, strlen( $from ) + 1 ) );
}

/**
 * Up to $count names in a folder after a name, sorted by their bytes. Never holds the whole folder: one can have
 * hundreds of thousands of files.
 *
 * @param string      $dir   Folder (real path).
 * @param string|null $after Name.
 * @param int         $count How many.
 * @return string[]|null Null when it cannot be read or entered, or is no longer that folder.
 */
function wpshq_backup_names( $dir, $after, $count ) {
	$handle = wpshq_backup_in(
		$dir,
		function () {
			return @opendir( '.' );
		}
	);
	if ( ! $handle ) {
		return null;
	}
	$names = array();
	$last  = null; // Names after this one can't be among the first $count.
	while ( false !== ( $name = readdir( $handle ) ) ) { // phpcs:ignore Generic.CodeAnalysis.AssignmentInCondition
		if ( '.' === $name || '..' === $name || ( null !== $after && strcmp( $name, $after ) <= 0 ) || ( null !== $last && strcmp( $name, $last ) > 0 ) ) {
			continue;
		}
		$names[] = $name;
		if ( count( $names ) >= 2 * $count ) {
			sort( $names, SORT_STRING );
			$names = array_slice( $names, 0, $count );
			$last  = end( $names );
		}
	}
	closedir( $handle );
	sort( $names, SORT_STRING );
	// Asked after reading: a folder swapped for a link meanwhile must not name files from elsewhere.
	return wpshq_backup_is_real( $dir ) ? array_slice( $names, 0, $count ) : null;
}

/**
 * Lists a root in a fixed order: each folder's names sorted by their bytes, a folder's content at its place.
 *
 * @param array<string, string> $roots    The site's folders.
 * @param array                 $places   From wpshq_backup_make_places().
 * @param float                 $deadline When to stop.
 * @param string                $root     Root id.
 * @param mixed                 $after    "next" of the page before.
 * @param int                   $limit    Entries per page.
 * @return array|null Null when the root or the position is none.
 */
function wpshq_backup_list_in( $roots, $places, $deadline, $root, $after, $limit ) {
	$dir  = $roots[ $root ] ?? null;
	$from = null === $after ? '' : wpshq_backup_path_in( $after );
	if ( null === $dir || null === $from ) {
		return null;
	}
	$page = array(
		'time'     => time(),
		'files'    => array(),
		'folders'  => array(),
		'problems' => array(),
		'last'     => null,
		'seen'     => 0,
		'limit'    => $limit,
		'only'     => 'config' === $root ? 'wp-config.php' : null,
		'roots'    => $roots,
		'places'   => $places,
		'deadline' => $deadline,
	);
	$done = wpshq_backup_walk( $page, $dir, '', '' === $from ? array() : explode( '/', $from ) );
	return array(
		'files'    => $page['files'],
		'folders'  => $page['folders'],
		'time'     => $page['time'],
		'next'     => $done || null === $page['last'] ? null : wpshq_backup_path_out( $page['last'] ),
		'problems' => $page['problems'],
	);
}

/**
 * Walks one folder.
 *
 * @param array    $page  The page being filled.
 * @param string   $dir   Real path of the folder.
 * @param string   $rel   Its path below the root with a trailing slash; '' for the root.
 * @param string[] $after Parts of the path to go on after, seen from this folder.
 * @return bool False when the page is full.
 */
function wpshq_backup_walk( &$page, $dir, $rel, $after ) {
	$last = array_shift( $after );
	if ( $after && ! wpshq_backup_visit( $page, $dir, $rel, $last, $after ) ) {
		return false;
	}
	do {
		$names = null === $page['only'] ? wpshq_backup_names( $dir, $last, $page['limit'] ) : array( $page['only'] );
		if ( null === $names ) {
			$page['problems'][] = array(
				'path' => wpshq_backup_path_out( '' === $rel ? '.' : rtrim( $rel, '/' ) ),
				'why'  => 'unreadable',
			);
			return true;
		}
		foreach ( $names as $name ) {
			// Always at least one entry, or a slow server would never get on.
			if ( $page['seen'] && ( $page['seen'] >= $page['limit'] || microtime( true ) > $page['deadline'] ) ) {
				return false;
			}
			if ( ! wpshq_backup_visit( $page, $dir, $rel, $name, array() ) ) {
				return false;
			}
			$last = $name;
		}
		$more = null === $page['only'] && count( $names ) === $page['limit'];
	} while ( $more );
	return true;
}

/**
 * Lists one entry. A folder is walked first and listed after what is in it.
 *
 * @param array    $page  The page being filled.
 * @param string   $dir   Real path of the folder it is in.
 * @param string   $rel   That folder's path below the root.
 * @param string   $name  Its name.
 * @param string[] $after Where to go on inside it.
 * @return bool False when the page is full.
 */
function wpshq_backup_visit( &$page, $dir, $rel, $name, $after ) {
	$full = $dir . '/' . $name;
	$stat = @lstat( $full );
	$kind = wpshq_backup_kind( $stat );
	$why  = '';
	if ( 'dir' === $kind || 'file' === $kind ) {
		$why = wpshq_backup_left_out( $full, 'dir' === $kind, $page['places'] );
		if ( '' === $why && 'dir' === $kind ) {
			// Another root inside this one is listed under its own name.
			if ( ! in_array( $full, $page['roots'], true ) ) {
				if ( ! wpshq_backup_walk( $page, $full, $rel . $name . '/', $after ) ) {
					return false;
				}
				$page['folders'][] = array(
					'path' => wpshq_backup_path_out( $rel . $name ),
					'mode' => $stat['mode'] & 07777,
				);
			}
		} elseif ( '' === $why && ! is_readable( $full ) ) {
			$why = 'unreadable';
		}
	} elseif ( 'link' === $kind ) {
		// A link to another root (wp-content kept elsewhere) leaves nothing out.
		$why = in_array( wpshq_backup_real( $full ), $page['roots'], true ) ? '' : 'link';
	} elseif ( '' !== $kind ) {
		$why = 'not_a_file';
	}
	if ( '' !== $why ) {
		$page['problems'][] = array(
			'path' => wpshq_backup_path_out( $rel . wpshq_backup_hide( $name, $why ) ),
			'why'  => $why,
		);
	} elseif ( 'file' === $kind ) {
		$page['files'][] = array(
			'path'  => wpshq_backup_path_out( $rel . $name ),
			'size'  => $stat['size'],
			'mtime' => $stat['mtime'],
			'ctime' => $stat['ctime'],
			'mode'  => $stat['mode'] & 07777,
		);
	}
	$page['last'] = $rel . $name;
	++$page['seen'];
	return true;
}

/**
 * The name of the folder of kept versions protects it on nginx, so it is not told.
 *
 * @param string $name Its name or path.
 * @param string $why  Why it is left out.
 * @return string
 */
function wpshq_backup_hide( $name, $why ) {
	return 'kept_versions' === $why ? (string) preg_replace( '#wpshq-kept-[^/]*$#', 'wpshq-kept-*', $name ) : $name;
}

/**
 * Runs a query on the site's own connection.
 *
 * @param mysqli $db   Connection.
 * @param string $sql  Query.
 * @param int    $mode MYSQLI_STORE_RESULT or MYSQLI_USE_RESULT.
 * @return mysqli_result|true
 * @throws RuntimeException With the server's error number.
 */
function wpshq_backup_query( $db, $sql, $mode = MYSQLI_STORE_RESULT ) {
	try {
		$result = $db->query( $sql, $mode );
	} catch ( mysqli_sql_exception $e ) { // Another plugin may have turned exceptions on.
		$result = false;
	}
	if ( false === $result ) {
		throw new RuntimeException( 'query failed', (int) $db->errno );
	}
	return $result;
}

/**
 * All rows of a query, column names in lower case (MySQL 8 and MariaDB differ in information_schema).
 *
 * @param mysqli $db  Connection.
 * @param string $sql Query.
 * @return array[]
 */
function wpshq_backup_all( $db, $sql ) {
	return array_map( 'array_change_key_case', wpshq_backup_query( $db, $sql )->fetch_all( MYSQLI_ASSOC ) );
}

/**
 * A quoted name.
 *
 * @param string $name Table, column or index.
 * @return string
 */
function wpshq_backup_name( $name ) {
	return '`' . str_replace( '`', '``', $name ) . '`';
}

/**
 * A quoted string of valid UTF-8, on one line.
 *
 * @param string $text Text.
 * @return string
 */
function wpshq_backup_quote( $text ) {
	return "'" . strtr(
		$text,
		array(
			'\\'   => '\\\\',
			"'"    => "\\'",
			"\0"   => '\\0',
			"\n"   => '\\n',
			"\r"   => '\\r',
			"\x1a" => '\\Z',
		)
	) . "'";
}

/**
 * The connections of apps to this site: credentials that would come back to life with a restore, so without their rows.
 *
 * @param string $table Table.
 * @return bool
 */
function wpshq_backup_is_sign_ins( $table ) {
	return str_ends_with( strtolower( $table ), 'cm_mcp_oauth_tokens' );
}

/**
 * Prefixes of another WordPress that start with ours ("wp_" and "wp_shop_"). All four tables, because a plugin may well have
 * one called wp_something_options. "wp_2_" is a site of this network.
 *
 * @param array  $names     Tables that start with our prefix.
 * @param string $prefix    Our prefix.
 * @param bool   $multisite Whether we are a network.
 * @return string[]
 */
function wpshq_backup_other_prefixes( $names, $prefix, $multisite ) {
	$found = array_fill_keys( $names, true );
	$out   = array();
	foreach ( $names as $name ) {
		$name  = (string) $name;
		$other = substr( $name, 0, -strlen( 'options' ) );
		if ( str_ends_with( $name, 'options' ) && $other !== $prefix && isset( $found[ $other . 'posts' ], $found[ $other . 'postmeta' ], $found[ $other . 'term_taxonomy' ] )
			&& ! ( $multisite && preg_match( '/^\d+_$/D', substr( $other, strlen( $prefix ) ) ) ) ) {
			$out[] = $other;
		}
	}
	return $out;
}

/**
 * What the database has for this site, and what it has that is left out.
 *
 * @param mysqli $db   Connection.
 * @param array  $site prefix, users, usermeta and multisite.
 * @return array{tables: array<string, array>, left_out: array[]} Tables as information_schema.TABLES lists them.
 */
function wpshq_backup_tables_of( $db, $site ) {
	$prefix = $site['prefix'];
	// Where the server ignores the case of table names, "WP_posts" may be stored as "wp_posts".
	$fold  = '0' !== (string) wpshq_backup_query( $db, 'SELECT @@lower_case_table_names' )->fetch_row()[0];
	$plain = function ( $name ) use ( $fold ) {
		return $fold ? strtolower( $name ) : $name;
	};
	$found = array();
	$rest  = array();
	foreach ( wpshq_backup_all( $db, 'SELECT TABLE_NAME, TABLE_TYPE, ENGINE, TABLE_ROWS, DATA_LENGTH FROM information_schema.TABLES WHERE TABLE_SCHEMA = DATABASE()' ) as $row ) {
		if ( wpshq_restore_is_own_table( $row['table_name'] ) ) {
			continue; // Old and new tables of a restore: gone in a day.
		}
		if ( str_starts_with( $plain( $row['table_name'] ), $plain( $prefix ) ) ) {
			$found[ $plain( $row['table_name'] ) ] = $row;
		} else {
			$rest[ $plain( $row['table_name'] ) ] = $row;
		}
	}
	$others = wpshq_backup_other_prefixes( array_keys( $found ), $plain( $prefix ), $site['multisite'] );
	$out    = array(
		'tables'   => array(),
		'left_out' => array(),
	);
	foreach ( $found as $name => $row ) {
		$why = 'VIEW' === $row['table_type'] || 'SEQUENCE' === $row['table_type'] ? strtolower( $row['table_type'] ) : '';
		foreach ( $others as $other ) {
			$why = str_starts_with( (string) $name, $other ) ? 'other_site' : $why;
		}
		if ( '' === $why ) {
			$out['tables'][ $row['table_name'] ] = $row;
		} else {
			$out['left_out'][] = wpshq_backup_left_out_name( 'other_site' === $why ? 'table' : $why, $row['table_name'], $why );
		}
	}
	// CUSTOM_USER_TABLE and CUSTOM_USER_META_TABLE can name any table, also one that several sites share.
	foreach ( array( $site['users'], $site['usermeta'] ) as $name ) {
		$row = $rest[ $plain( $name ) ] ?? null;
		if ( isset( $found[ $plain( $name ) ] ) ) {
			continue;
		}
		if ( $row && 'BASE TABLE' === $row['table_type'] && wpshq_backup_users_alone( $db, $site, ( $found + $rest )[ $plain( $site['usermeta'] ) ] ?? null ) ) {
			$out['tables'][ $row['table_name'] ] = $row;
		} else {
			$out['left_out'][] = wpshq_backup_left_out_name( 'table', $name, $row ? 'shared_users' : 'other_database' );
		}
		unset( $rest[ $plain( $name ) ] );
	}
	foreach ( $rest as $row ) {
		$out['left_out'][] = wpshq_backup_left_out_name( in_array( $row['table_type'], array( 'VIEW', 'SEQUENCE' ), true ) ? strtolower( $row['table_type'] ) : 'table', $row['table_name'], 'other_prefix' );
	}
	return $out;
}

/**
 * Whether users with another prefix belong to this site alone. Every site keeps a user's role under its own prefix, so
 * what else is in there tells. A plugin's name that looks like another site's counts as one: then the tables are only named.
 *
 * @param mysqli     $db   Connection.
 * @param array      $site prefix and multisite.
 * @param array|null $meta The table of user details, when it is in this database.
 * @return bool
 */
function wpshq_backup_users_alone( $db, $site, $meta ) {
	if ( ! $meta ) {
		return false;
	}
	$keys = array_column( wpshq_backup_query( $db, 'SELECT DISTINCT meta_key FROM ' . wpshq_backup_name( $meta['table_name'] ) . " WHERE meta_key LIKE '%capabilities'" )->fetch_all(), 0 );
	$ours = preg_grep( '/^' . preg_quote( $site['prefix'], '/' ) . ( $site['multisite'] ? '(\d+_)?' : '' ) . 'capabilities$/D', $keys );
	return $keys && count( $ours ) === count( $keys );
}

/**
 * An entry of left_out that is not a file.
 *
 * @param string $what table, rows (the table comes without them), view, sequence, trigger, procedure, function or event.
 * @param string $name Its name.
 * @param string $why  Why.
 * @return array
 */
function wpshq_backup_left_out_name( $what, $name, $why ) {
	return array(
		'what' => $what,
		'root' => null,
		'path' => $name,
		'why'  => $why,
	);
}

/**
 * Opens a file of the folder PHP stands in, and nothing else that took its name.
 *
 * @param string $name "./" and its name.
 * @param string $full Its whole path.
 * @param string $mode For fopen().
 * @return resource|string An error: unreadable or not_allowed.
 */
function wpshq_backup_open( $name, $full, $mode ) {
	$handle = @fopen( $name, $mode );
	if ( ! $handle ) {
		return 'unreadable';
	}
	// The name may have become a link between the check and fopen(): what is open has to be the file that is there.
	$opened = fstat( $handle );
	$there  = wpshq_backup_is_real( $full ) ? @lstat( $name ) : false;
	if ( ! $opened || 'file' !== wpshq_backup_kind( $there ) || $opened['ino'] !== $there['ino'] || $opened['dev'] !== $there['dev'] ) {
		fclose( $handle );
		return 'not_allowed';
	}
	return $handle;
}

/**
 * Why a step stopped: a code the app knows, and the file or table it was at.
 */
final class WPSHQ_Restore_Stop extends Exception {

	/**
	 * File (as it travels) or table.
	 *
	 * @var string
	 */
	public $at;

	/**
	 * The database's error number.
	 *
	 * @var int
	 */
	public $number;

	public function __construct( $error, $at = '', $number = 0 ) {
		parent::__construct( $error );
		$this->at     = $at;
		$this->number = $number;
	}
}

/**
 * What the app wrote into a file that a person puts there.
 *
 * @param string $text WPSHQ_RESTORE_HAND.
 * @return array|false|null Null in a file of restore-begin; false when a value isn't what it has to be.
 */
function wpshq_restore_hand( $text = WPSHQ_RESTORE_HAND ) {
	if ( '' === $text ) {
		return null;
	}
	$json  = strlen( $text ) > 65536 ? '' : (string) base64_decode( $text, true ); // phpcs:ignore WordPress.PHP.DiscouragedPHPFunctions.obfuscation_base64_decode -- so that nothing in it can be PHP
	$hand  = json_decode( $json, true, 8 );
	$plain = fn( $value, $most ) => is_string( $value ) && '' !== $value && strlen( $value ) <= $most && ! preg_match( '/[\x00-\x1f\x7f]/', $value );
	if ( ! is_array( $hand ) || ! $plain( $hand['url'] ?? null, 2048 ) || ! is_array( $hand['layout'] ?? null ) || ! is_array( $hand['layout']['folders'] ?? null )
		|| ! is_string( $hand['prefix'] ?? null ) || ! preg_match( '/^[A-Za-z0-9_]{1,50}$/D', $hand['prefix'] ) // What WordPress takes, and never none: every table would be the site's.
		|| ! $plain( $hand['users'] ?? null, 64 ) || ! $plain( $hand['usermeta'] ?? null, 64 ) || $hand['users'] === $hand['usermeta']
		|| ! is_bool( $hand['multisite'] ?? null ) || ! is_bool( $hand['https'] ?? null ) || ! is_string( $hand['layout']['folders']['content'] ?? null ) ) {
		return false;
	}
	foreach ( $hand['layout']['folders'] as $way ) {
		if ( null !== $way && ! is_string( $way ) ) {
			return false;
		}
	}
	$url = parse_url( $hand['url'] ); // phpcs:ignore WordPress.WP.AlternativeFunctions.parse_url_parse_url -- no WordPress
	if ( ! is_array( $url ) || ! in_array( $url['scheme'] ?? '', array( 'http', 'https' ), true ) || ! preg_match( '/^(?:[a-z0-9._-]+|\[[0-9a-f:.]+\])$/iD', $url['host'] ?? '' ) || isset( $url['user'] ) || isset( $url['pass'] ) ) {
		return false;
	}
	// A backup can't talk anybody into plain http.
	$hand['https'] = $hand['https'] || ! wpshq_restore_is_local( $hand['url'] );
	return $hand;
}

/**
 * The working folder. A file that was put there by a person only knows its name, and finds out where the site is.
 *
 * @return string '' when there can't be one.
 */
function wpshq_restore_work() {
	static $work = null;
	if ( null === $work ) {
		$work = WPSHQ_RESTORE_WORK;
		$hand = wpshq_restore_hand();
		if ( null !== $hand ) {
			$found = $hand && preg_match( '/^[0-9a-f]{32}$/D', $work ) ? wpshq_restore_find( $hand, (string) wpshq_backup_real( __DIR__ ) ) : null;
			$work  = $found ? $found['content'] . '/wpshq-restore-' . $work : '';
		}
	}
	return $work;
}

/**
 * Where the folders of a site are, or belong, on this server.
 *
 * @param array  $hand From wpshq_restore_hand().
 * @param string $base The WordPress folder (real path).
 * @return array{roots: array<string, string>, places: array, content: string}|null Null when one can't be told.
 */
function wpshq_restore_find( $hand, $base ) {
	$ways = $hand['layout']['folders'];
	$up   = $ways['config'] ?? '';
	if ( '' === $base || '' !== ( $ways['wordpress'] ?? '' ) || ! in_array( $up, array( '', '..' ), true ) || ( $up && null === wpshq_restore_lead( $base, $up ) ) ) {
		return null;
	}
	$dirs  = array();
	$roots = array( 'wordpress' => $base );
	foreach ( array( 'content', 'plugins', 'mu-plugins', 'uploads', 'themes' ) as $id ) {
		$way = $ways[ $id ] ?? null;
		if ( null === $way ) {
			$dirs[ $id ] = $dirs['content'] . '/' . $id; // In no backup. Nothing is written there because of this.
			continue;
		}
		$dirs[ $id ] = wpshq_restore_lead( $base, $way );
		// Nor a folder around WordPress: everything else in it would count as the site's.
		if ( null === $dirs[ $id ] || wpshq_backup_inside( $base, $dirs[ $id ] ) ) {
			return null;
		}
		if ( 'themes' !== $id ) {
			$roots[ $id ] = $dirs[ $id ];
		}
	}
	$roots = wpshq_backup_outer( $roots );
	if ( $up ) {
		$roots['config'] = dirname( $base );
	}
	return array(
		'roots'   => $roots,
		'places'  => wpshq_backup_make_places( $base, $dirs['content'], $dirs['uploads'], $dirs['plugins'], array_merge( array_values( $dirs ), array( $base . '/wp-admin', $base . '/wp-includes' ) ) ),
		'content' => $dirs['content'],
	);
}

/**
 * Where a way of wpshq_backup_from() leads: into the WordPress folder or the one around it, and nowhere else, also when there
 * are links on it.
 *
 * @param string $base The WordPress folder (real path).
 * @param string $way  "wp-content", "../app", "..", "".
 * @return string|null
 */
function wpshq_restore_lead( $base, $way ) {
	$around = dirname( $base );
	if ( preg_match( '#^([a-z]:)?[/\\\\]?$#iD', $around ) ) {
		$around = $base; // Around it is the whole server.
	}
	$up   = '..' === $way || str_starts_with( $way, '../' );
	$rest = $up ? substr( $way, 3 ) : $way;
	$path = '' === $rest ? '' : wpshq_backup_path_in( $rest );
	if ( null === $path || '../' === $way || ( $up && $around === $base ) ) {
		return null;
	}
	$at = $up ? $around : $base;
	foreach ( '' === $path ? array() : explode( '/', $path ) as $name ) {
		$at .= '/' . $name;
		if ( '' !== wpshq_restore_kind( $at ) ) {
			$at = wpshq_backup_real( $at );
			if ( null === $at || ! is_dir( $at ) ) {
				return null;
			}
		}
	}
	return wpshq_backup_inside( $at, $around ) ? $at : null;
}

/**
 * Whether a folder outside the WordPress folder belongs to another WordPress: there is one in it, or in a folder around it.
 *
 * @param string $dir       Folder.
 * @param string $base      The WordPress folder.
 * @param bool   $config_up This site's wp-config.php is one folder up.
 * @return bool
 */
function wpshq_restore_is_others( $dir, $base, $config_up ) {
	$around = dirname( $base );
	while ( true ) {
		if ( is_file( $dir . '/wp-load.php' ) || is_file( $dir . '/wp-settings.php' ) || ( is_file( $dir . '/wp-config.php' ) && ! ( $config_up && $dir === $around ) ) ) {
			return true;
		}
		if ( $dir === $around || dirname( $dir ) === $dir ) {
			return false;
		}
		$dir = dirname( $dir );
	}
}

/**
 * Whether this request is for the site's own address.
 *
 * @param string $url Address.
 * @return bool
 */
function wpshq_restore_is_host( $url ) {
	$url  = parse_url( strtolower( $url ) ); // phpcs:ignore WordPress.WP.AlternativeFunctions.parse_url_parse_url -- no WordPress
	$host = $url['host'] ?? '';
	$port = $url['port'] ?? 0;
	$sent = strtolower( (string) ( $_SERVER['HTTP_HOST'] ?? '' ) ); // phpcs:ignore WordPress.Security -- compared, never used
	// Nobody sends the port that goes without saying.
	return $port && ( 'https' === $url['scheme'] ? 443 : 80 ) !== $port ? $sent === $host . ':' . $port : 1 === preg_match( '/^' . preg_quote( $host, '/' ) . '(?::\d+)?$/D', $sent );
}

/**
 * When a restore's file is to go. Nobody can put a new one there unasked where a person had to, so that one stays for the
 * day in which the restore can be undone.
 *
 * @param int    $expires As its file says.
 * @param string $work    Working folder.
 * @return int
 */
function wpshq_restore_ends( $expires, $work ) {
	if ( '' === $work || empty( wpshq_restore_site( $work )['hand'] ) ) {
		return $expires;
	}
	$journal = wpshq_restore_journal( array( 'work' => $work ) );
	return 'S' === $journal['phase'] ? max( $expires, $journal['since'] + 86400 ) : $expires;
}

/**
 * Answers one request.
 *
 * @param string $known SHA-256 of the secret; '' in the plugin's own copy.
 * @param int    $ends  When this file is to go.
 * @return Closure|null What is left to do once the site's wp-load.php was loaded; null when the answer is out.
 */
function wpshq_restore_door( $known, $ends ) {
	error_reporting( 0 ); // phpcs:ignore WordPress.PHP.DiscouragedPHPFunctions, WordPress.PHP.DevelopmentFunctions, PluginCheck.CodeAnalysis.PHPErrorReporting -- a warning would show paths
	ini_set( 'display_errors', '0' ); // phpcs:ignore WordPress.PHP.IniSet, Squiz.PHP.DiscouragedFunctions, PluginCheck.CodeAnalysis.PHPErrorReporting -- as above
	ignore_user_abort( true ); // A step finishes even if the app goes away.
	wpshq_restore_headers();
	if ( '' === $known ) {
		wpshq_restore_no();
	}
	$hand = wpshq_restore_hand();
	// While something is being undone or cleaned up the app still needs it.
	if ( time() >= wpshq_restore_ends( $ends, wpshq_restore_work() ) && wpshq_restore_may_end( wpshq_restore_work(), array( 'F', 'R', 'U', 'K', 'X' ) ) ) {
		unlink( __FILE__ );
		wpshq_restore_no();
	}
	$secret = $_SERVER['HTTP_X_WPSHQ_RESTORE'] ?? ''; // phpcs:ignore WordPress.Security -- only its hash is used
	if ( ! is_string( $secret ) || '' === $secret ) {
		wpshq_restore_no();
	}
	$site = wpshq_restore_site( wpshq_restore_work() );
	if ( ! hash_equals( $known, hash( 'sha256', $secret ) ) ) {
		// A try that can't be counted counts as the last one.
		$tries = wpshq_restore_work() . '/tries';
		if ( ! wpshq_backup_is_real( wpshq_restore_work() ) || ! file_put_contents( $tries, '.', FILE_APPEND | LOCK_EX ) || strlen( (string) file_get_contents( $tries ) ) >= WPSHQ_RESTORE_TRIES ) {
			unlink( __FILE__ );
		}
		wpshq_restore_no();
	}
	if ( 'POST' !== ( $_SERVER['REQUEST_METHOD'] ?? '' ) || ( ! empty( $site['https'] ) && ! wpshq_restore_is_https() ) ) { // phpcs:ignore WordPress.Security.ValidatedSanitizedInput -- there is no WordPress here, and it is only compared
		wpshq_restore_no();
	}
	if ( $hand && ( ( $hand['https'] && ! wpshq_restore_is_https() ) || ! wpshq_restore_is_host( $hand['url'] ) ) ) {
		wpshq_restore_no();
	}
	if ( false === $hand && ! wpshq_restore_is_https() && ! wpshq_restore_is_local( 'http://' . ( $_SERVER['HTTP_HOST'] ?? '' ) ) ) { // phpcs:ignore WordPress.Security -- compared, never used
		wpshq_restore_no();
	}
	$body  = (int) ( $_SERVER['CONTENT_LENGTH'] ?? 0 ) > WPSHQ_RESTORE_BODY ? '' : (string) file_get_contents( 'php://input', false, null, 0, WPSHQ_RESTORE_BODY + 1 ); // phpcs:ignore WordPress.Security.ValidatedSanitizedInput -- there is no WordPress here, and it is cast to a number
	$input = strlen( $body ) > WPSHQ_RESTORE_BODY ? null : json_decode( $body, true );
	unset( $body );
	$out = is_array( $input ) ? wpshq_restore_answer( $site, $input ) : array( 'error' => 'bad_request' );
	if ( ( $out['then'] ?? null ) instanceof Closure ) {
		return $out['then'];
	}
	wpshq_restore_say( $out );
	return null;
}

/**
 * The headers of every answer.
 */
function wpshq_restore_headers() {
	header( 'Cache-Control: no-store' );
	header_remove( 'X-Powered-By' );
}

/**
 * Sends an answer.
 *
 * @param array $out Answer.
 */
function wpshq_restore_say( $out ) {
	header( 'Content-Type: application/json' );
	header( 'X-Content-Type-Options: nosniff' );
	echo json_encode( $out, JSON_INVALID_UTF8_SUBSTITUTE ); // phpcs:ignore WordPress.WP.AlternativeFunctions
}

/**
 * The one answer to everything that is wrong.
 *
 * @return never
 */
function wpshq_restore_no() {
	http_response_code( 404 );
	exit;
}

/**
 * Whether this request came encrypted, also through a proxy that says so. Lying about it only exposes the liar's own secret.
 *
 * @return bool
 */
function wpshq_restore_is_https() {
	foreach ( array( 'HTTPS', 'REQUEST_SCHEME', 'HTTP_X_FORWARDED_PROTO', 'HTTP_X_FORWARDED_SSL', 'HTTP_CF_VISITOR' ) as $name ) {
		$said = strtolower( (string) ( $_SERVER[ $name ] ?? '' ) ); // phpcs:ignore WordPress.Security -- compared, never used
		if ( 'on' === $said || '1' === $said || preg_match( '/^https\b|"https"/', $said ) ) {
			return true;
		}
	}
	return '443' === (string) ( $_SERVER['SERVER_PORT'] ?? '' ); // phpcs:ignore WordPress.Security.ValidatedSanitizedInput -- there is no WordPress here, and it is only compared
}

/**
 * Whether an address is on this computer or a local network, where plain http is all there is. The app has the same list.
 *
 * @param string $url Address.
 * @return bool
 */
function wpshq_restore_is_local( $url ) {
	// phpcs:ignore WordPress.WP.AlternativeFunctions.parse_url_parse_url -- no WordPress
	$host = trim( strtolower( (string) parse_url( $url, PHP_URL_HOST ) ), '[]' );
	if ( filter_var( $host, FILTER_VALIDATE_IP ) ) {
		return ! filter_var( $host, FILTER_VALIDATE_IP, FILTER_FLAG_NO_PRIV_RANGE | FILTER_FLAG_NO_RES_RANGE );
	}
	return 'localhost' === $host || preg_match( '/\.(local|localhost|test|internal|lan|home\.arpa)$/D', $host );
}

/**
 * What the connector wrote down about the site, or null when the working folder is gone.
 *
 * @param string $work Working folder.
 * @return array|null
 */
function wpshq_restore_site( $work ) {
	$text = '' === $work ? false : @file_get_contents( $work . '/site.php' );
	$site = false === $text ? null : json_decode( (string) strstr( $text, "\n" ), true );
	return is_array( $site ) ? $site : null;
}

/**
 * The files that keep visitors out of a folder: name => content.
 *
 * @return array<string, string>
 */
function wpshq_kept_guards() {
	return array(
		'index.php'  => "<?php\n// Silence is golden.\n",
		// RedirectMatch too: a kept plugin's own .htaccess can grant access again, but not take a redirect away.
		'.htaccess'  => "<IfModule mod_authz_core.c>\n\tRequire all denied\n</IfModule>\n<IfModule !mod_authz_core.c>\n\tOrder deny,allow\n\tDeny from all\n</IfModule>\n<IfModule mod_alias.c>\n\tRedirectMatch 403 ^\n</IfModule>\n",
		'web.config' => "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<configuration>\n\t<system.webServer>\n\t\t<security>\n\t\t\t<authorization>\n\t\t\t\t<remove users=\"*\" roles=\"\" verbs=\"\" />\n\t\t\t\t<add accessType=\"Deny\" users=\"*\" />\n\t\t\t</authorization>\n\t\t</security>\n\t</system.webServer>\n</configuration>\n",
	);
}

/**
 * Makes the working folder, closed to visitors like the one with kept versions, and writes down what the site is.
 *
 * @param string $work  Folder.
 * @param array  $about Like wpshq_restore_about_site().
 * @return bool
 */
function wpshq_restore_make_work( $work, $about ) {
	if ( ! is_dir( $work ) && ! @mkdir( $work, 0700 ) ) {
		return false;
	}
	foreach ( wpshq_kept_guards() as $name => $text ) {
		if ( strlen( $text ) !== @file_put_contents( $work . '/' . $name, $text, LOCK_EX ) ) {
			return false;
		}
	}
	@unlink( $work . '/tries' );
	return wpshq_restore_note( $work, $about ) && wpshq_backup_is_real( $work );
}

/**
 * Writes down what the site is, in a PHP file that ends at once: it can hold the database's password, and nginx reads no
 * .htaccess.
 *
 * @param string $work  Working folder.
 * @param array  $about Like wpshq_restore_about_site().
 * @return bool
 */
function wpshq_restore_note( $work, $about ) {
	$json = json_encode( $about ); // phpcs:ignore WordPress.WP.AlternativeFunctions
	$new  = $work . '/site.new.php';
	$text = "<?php exit; ?>\n" . $json;
	return false !== $json && false !== @file_put_contents( $new, '' ) && chmod( $new, 0600 ) && strlen( $text ) === @file_put_contents( $new, $text ) && rename( $new, $work . '/site.php' );
}

/**
 * Runs what the app asked for.
 *
 * @param array|null $site  From wpshq_restore_site().
 * @param array      $input The request.
 * @return array
 */
function wpshq_restore_answer( $site, $input ) {
	$do   = $input['do'] ?? '';
	$hand = wpshq_restore_hand();
	$work = wpshq_restore_work();
	if ( false === $hand ) {
		return array( 'error' => 'bad_file' );
	}
	$opens = $hand && 'open' === $do;
	if ( ! $opens && ( null === $site || ! wpshq_backup_is_real( $work ) ) ) {
		// "keep" and "discard" delete the working folder first and this file last.
		if ( 'keep' !== $do && 'discard' !== $do ) {
			return array( 'error' => 'gone' );
		}
		// What cleaning up leaves last can still be there.
		$c = wpshq_restore_context( $work, array() );
		return ! wpshq_backup_is_real( $work ) || wpshq_restore_remove_work( $c ) ? wpshq_restore_close() : array( 'done' => false );
	}
	$steps = array(
		'look'    => 'wpshq_restore_look',
		'compare' => 'wpshq_restore_compare',
		'put'     => 'wpshq_restore_put',
		'rows'    => 'wpshq_restore_rows',
		'switch'  => 'wpshq_restore_switch',
		'settle'  => 'wpshq_restore_settle',
		'clear'   => 'wpshq_restore_clear',
		'undo'    => 'wpshq_restore_undo',
		'keep'    => 'wpshq_restore_keep',
		'discard' => 'wpshq_restore_discard',
		'state'   => 'wpshq_restore_state',
		'good'    => 'wpshq_restore_good',
		'stays'   => 'wpshq_restore_stays',
	);
	if ( $hand ) {
		// What the tools of the connector tell while there is a WordPress.
		$steps += array(
			'open'   => 'wpshq_restore_open',
			'login'  => 'wpshq_restore_login',
			'use'    => 'wpshq_restore_use',
			'files'  => 'wpshq_restore_list',
			'tables' => 'wpshq_restore_tables_now',
			'gained' => 'wpshq_restore_gained_since',
		);
	}
	if ( ! is_string( $do ) || ! isset( $steps[ $do ] ) ) {
		return array( 'error' => 'unknown' );
	}
	try {
		$c = wpshq_restore_context( $work, $opens ? wpshq_restore_make_here( $hand, $work, $site ) : $site );
		// A login somebody typed in is written down nowhere: it comes with each request that needs it.
		$c['typed'] = $input['typed'] ?? null;
		// One step at a time: the app may have given up on a request that is still at work.
		$lock = wpshq_restore_lock( $work );
		if ( is_string( $lock ) ) {
			return array( 'error' => $lock );
		}
		$out = $steps[ $do ]( $c, $input );
		return ! empty( $out['done'] ) && ( 'keep' === $do || 'discard' === $do ) ? wpshq_restore_close() : $out;
	} catch ( WPSHQ_Restore_Stop $e ) {
		return array(
			'error'  => $e->getMessage(),
			'at'     => $e->at,
			'number' => $e->number,
		);
	} catch ( RuntimeException $e ) {
		return array(
			'error'  => wpshq_restore_database_error( $e->getCode() ),
			'at'     => '',
			'number' => $e->getCode(),
		);
	} catch ( Throwable $e ) {
		return array(
			'error' => 'internal',
			'at'    => $e->getLine() . '',
		);
	}
}

/**
 * The end: this file deletes itself. One that a person put there may belong to another user of the server than PHP is. Then it
 * says so and goes on answering nobody.
 *
 * @return array
 */
function wpshq_restore_close() {
	$gone = unlink( __FILE__ );
	return wpshq_restore_hand() ? array(
		'done'      => true,
		'file_left' => ! $gone,
	) : array( 'done' => $gone );
}

/**
 * Holds the restore for one step, as long as the handle lives.
 *
 * @param string $work Working folder.
 * @return resource|string An error: busy or not_writable.
 */
function wpshq_restore_lock( $work ) {
	$lock = @fopen( $work . '/lock', 'cb' );
	if ( ! $lock ) {
		return 'not_writable';
	}
	return flock( $lock, LOCK_EX | LOCK_NB ) ? $lock : 'busy';
}

/**
 * Whether a restore may end without a person once its time is over: not half way, where a new file like this one would need
 * a WordPress that works, and not switched, unless the app has found the site well since.
 *
 * @param string   $work Working folder.
 * @param string[] $busy Phases it goes on in.
 * @return bool
 */
function wpshq_restore_may_end( $work, $busy = array( 'F', 'R' ) ) {
	if ( '' === $work ) {
		return true; // It never began.
	}
	$phase = wpshq_restore_journal( array( 'work' => $work ) )['phase'];
	return ! in_array( $phase, $busy, true ) && ( 'S' !== $phase || is_file( $work . '/good' ) );
}

/**
 * What every step needs.
 *
 * @param string      $work Working folder.
 * @param array       $site From wpshq_restore_site().
 * @param mysqli|null $db   An open connection; otherwise one is made when it is needed.
 * @return array
 */
function wpshq_restore_context( $work, $site, $db = null ) {
	$time = (int) ini_get( 'max_execution_time' );
	return array(
		'work'     => $work,
		'id'       => substr( $work, -32, 8 ),
		'site'     => $site,
		'db'       => $db,
		'deadline' => (float) ( $_SERVER['REQUEST_TIME_FLOAT'] ?? microtime( true ) ) + ( $time > 0 ? max( 1, min( 20, intdiv( $time, 2 ) ) ) : 20 ), // phpcs:ignore WordPress.Security.ValidatedSanitizedInput -- set by PHP, cast to a number
	);
}

/**
 * The app's word for a database error.
 *
 * @param int $number Error number.
 * @return string
 */
function wpshq_restore_database_error( $number ) {
	$words = array(
		3    => 'disk_full',
		28   => 'disk_full',
		1021 => 'disk_full',
		1114 => 'disk_full',
		1153 => 'row_too_large',
		2006 => 'row_too_large', // How a server takes a statement bigger than it allows.
		1205 => 'in_use',
		1969 => 'in_use',
		3024 => 'in_use',
	);
	return $words[ $number ] ?? 'database';
}

/**
 * The site's database, in the session the backup's rows were written for.
 *
 * @param array $c Context.
 * @return mysqli
 * @throws WPSHQ_Restore_Stop When it can't be opened.
 */
function wpshq_restore_db( &$c ) {
	if ( $c['db'] ) {
		return $c['db'];
	}
	$login = wpshq_restore_chosen( $c );
	$db    = $login ? wpshq_restore_connect( $login ) : 0;
	if ( is_int( $db ) ) {
		throw new WPSHQ_Restore_Stop( 'no_database', '', $db );
	}
	foreach ( WPSHQ_BACKUP_SESSION as $sql ) {
		wpshq_backup_query( $db, $sql );
	}
	// Whoever holds a table must not keep the site waiting.
	wpshq_backup_query( $db, 'SET SESSION lock_wait_timeout = 15' );
	$c['db'] = $db;
	return $db;
}

/**
 * The login of the database this restore is for.
 *
 * @param array $c Context.
 * @return array<string, mixed>|null
 * @throws WPSHQ_Restore_Stop When nobody chose one yet, or its password was typed in and isn't with this request.
 */
function wpshq_restore_chosen( $c ) {
	$login = $c['site']['db'] ?? null;
	if ( empty( $c['site']['hand'] ) ) {
		return $login ?? wpshq_restore_config( $c['site']['config'] );
	}
	if ( $login && ! isset( $login['DB_PASSWORD'] ) && is_string( $c['typed']['DB_PASSWORD'] ?? null ) ) {
		$login['DB_PASSWORD'] = $c['typed']['DB_PASSWORD'];
	}
	if ( ! isset( $login['DB_PASSWORD'] ) ) {
		throw new WPSHQ_Restore_Stop( 'need_login' );
	}
	return $login;
}

/**
 * Opens a database.
 *
 * @param array $login   DB_NAME, DB_USER, DB_PASSWORD, DB_HOST and maybe flags.
 * @param int   $seconds How long to wait for the server; 0: as long as PHP does.
 * @return mysqli|int The server's error number.
 */
function wpshq_restore_connect( $login, $seconds = 0 ) {
	if ( ! class_exists( 'mysqli' ) ) {
		return 0;
	}
	mysqli_report( MYSQLI_REPORT_OFF );
	$db                           = mysqli_init();
	list( $host, $port, $socket ) = wpshq_restore_host( $login['DB_HOST'] );
	if ( ! $db ) {
		return 0;
	}
	if ( $seconds ) {
		$db->options( MYSQLI_OPT_CONNECT_TIMEOUT, $seconds );
	}
	if ( ! @$db->real_connect( $host, $login['DB_USER'], $login['DB_PASSWORD'], $login['DB_NAME'], $port, $socket, (int) ( $login['flags'] ?? 0 ) ) ) {
		return mysqli_connect_errno();
	}
	// A server the backup names could ask for files of this one. Not before: to connect sets it to what php.ini says.
	$db->options( MYSQLI_OPT_LOCAL_INFILE, 0 );
	return $db;
}

/**
 * Host, port and socket of a DB_HOST, the way WordPress reads it.
 *
 * @param string $host DB_HOST.
 * @return array{0: string, 1: int, 2: string|null}
 */
function wpshq_restore_host( $host ) {
	$socket = null;
	$at     = strpos( $host, ':/' );
	if ( false !== $at ) {
		$socket = substr( $host, $at + 1 );
		$host   = substr( $host, 0, $at );
	}
	$parts = substr_count( $host, ':' ) > 1 ? '/^\[?([0-9a-f:]+)(?:\]:(\d+))?/i' : '/^([^:\/]*)(?::(\d+))?/';
	preg_match( $parts, $host, $found );
	$name = $found[1] ?? '';
	return array( str_contains( $name, ':' ) ? '[' . $name . ']' : $name, (int) ( $found[2] ?? 0 ), $socket );
}

/**
 * The database's name and login in a wp-config.php, read without running it.
 *
 * @param string $file wp-config.php.
 * @return array<string, string>|null See wpshq_restore_config_in().
 */
function wpshq_restore_config( $file ) {
	$code = @file_get_contents( $file );
	return false === $code ? null : wpshq_restore_config_in( $code );
}

/**
 * The same in its text: only values written out as plain strings.
 *
 * @param string $code The file.
 * @param bool   $once Only when each is there once: of several PHP may run another than the first.
 * @return array<string, string>|null DB_NAME, DB_USER, DB_PASSWORD, DB_HOST and prefix; null when one can't be told.
 */
function wpshq_restore_config_in( $code, $once = false ) {
	$out = array();
	foreach ( wpshq_restore_config_values( $code )[1] as $name => $values ) {
		if ( 'MULTISITE' !== $name ) {
			// The first define() counts, as in PHP; of the prefix the last one.
			$out[ $name ] = $once && count( $values ) > 1 ? null : ( 'prefix' === $name ? end( $values ) : $values[0] )[0];
		}
	}
	return 5 === count( $out ) && ! in_array( null, $out, true ) ? $out : null;
}

/**
 * Where a wp-config.php sets what a restore has to know.
 *
 * @param string $code The file.
 * @return array{0: array, 1: array<string, array<int, array{0: string|null, 1: int}>>} Its tokens; and by name each value, null
 *                                                                                      when it isn't plain, with its token.
 */
function wpshq_restore_config_values( $code ) {
	if ( ! function_exists( 'token_get_all' ) ) {
		return array( array(), array() );
	}
	$all    = token_get_all( $code );
	$tokens = array();
	$at     = array();
	foreach ( $all as $i => $token ) {
		if ( ! is_array( $token ) || ! in_array( $token[0], array( T_WHITESPACE, T_COMMENT, T_DOC_COMMENT ), true ) ) {
			$tokens[] = $token;
			$at[]     = $i;
		}
	}
	$text  = function ( $token ) {
		if ( ! is_array( $token ) || T_CONSTANT_ENCAPSED_STRING !== $token[0] ) {
			return null;
		}
		$inside = substr( $token[1], 1, -1 );
		if ( "'" === $token[1][0] ) {
			return strtr(
				$inside,
				array(
					'\\\\' => '\\',
					"\\'"  => "'",
				)
			);
		}
		return str_contains( $inside, '\\' ) || str_contains( $inside, '$' ) ? null : $inside;
	};
	$found = array();
	foreach ( $tokens as $i => $token ) {
		if ( is_array( $token ) && 'define' === strtolower( ltrim( $token[1], '\\' ) ) && '(' === ( $tokens[ $i + 1 ] ?? '' ) && ',' === ( $tokens[ $i + 3 ] ?? '' ) ) {
			$name  = $text( $tokens[ $i + 2 ] );
			$value = $tokens[ $i + 4 ] ?? '';
			$whole = ')' === ( $tokens[ $i + 5 ] ?? '' );
			if ( in_array( $name, array( 'DB_NAME', 'DB_USER', 'DB_PASSWORD', 'DB_HOST' ), true ) ) {
				$found[ $name ][] = array( $whole ? $text( $value ) : null, $at[ $i + 4 ] ?? 0 );
			} elseif ( 'MULTISITE' === $name ) {
				$found[ $name ][] = array( $whole && is_array( $value ) ? strtolower( $value[1] ) : null, $at[ $i + 4 ] ?? 0 );
			}
		} elseif ( is_array( $token ) && '$table_prefix' === $token[1] && '=' === ( $tokens[ $i + 1 ] ?? '' ) ) {
			$found['prefix'][] = array( ';' === ( $tokens[ $i + 3 ] ?? '' ) ? $text( $tokens[ $i + 2 ] ) : null, $at[ $i + 2 ] ?? 0 );
		}
	}
	return array( $all, $found );
}

/**
 * Whether a wp-config.php makes the site a network.
 *
 * @param string $code The file.
 * @return bool
 */
function wpshq_restore_config_network( $code ) {
	return in_array( wpshq_restore_config_values( $code )[1]['MULTISITE'][0][0] ?? '', array( 'true', '1' ), true );
}

/**
 * A wp-config.php with another login for the database and nothing else changed.
 *
 * @param string                $code  The file.
 * @param array<string, string> $login DB_NAME, DB_USER, DB_PASSWORD and DB_HOST.
 * @return string|null Null when the result doesn't say what it has to.
 */
function wpshq_restore_config_with( $code, $login ) {
	list( $tokens, $found ) = wpshq_restore_config_values( $code );
	$was                    = wpshq_restore_config_in( $code, true );
	$login                  = array_intersect_key( $login, array_flip( array( 'DB_NAME', 'DB_USER', 'DB_PASSWORD', 'DB_HOST' ) ) );
	if ( ! $was || 4 !== count( $login ) ) {
		return null;
	}
	foreach ( $login as $name => $value ) {
		$tokens[ $found[ $name ][0][1] ] = "'" . addcslashes( $value, "\\'" ) . "'";
	}
	$new = implode( '', array_map( fn( $token ) => is_array( $token ) ? $token[1] : $token, $tokens ) );
	// phpcs:ignore Universal.Operators.StrictComparisons -- the order doesn't matter
	return wpshq_restore_config_in( $new, true ) == $login + $was ? $new : null;
}

/**
 * Bytes as wpshq_backup_pack() packed them, or null when they are not what was sent.
 *
 * @param array $in data, gz and sha256.
 * @return string|null
 */
function wpshq_restore_unpack( $in ) {
	$bytes = base64_decode( (string) ( $in['data'] ?? '' ), true ); // phpcs:ignore WordPress.PHP.DiscouragedPHPFunctions.obfuscation_base64_decode -- JSON cannot carry bytes
	if ( false !== $bytes && ! empty( $in['gz'] ) ) {
		// Zeros pack a thousand times: stop at more than any request is meant to bring.
		$bytes = @gzdecode( $bytes, WPSHQ_RESTORE_BODY );
	}
	return is_string( $bytes ) && hash( 'sha256', $bytes ) === ( $in['sha256'] ?? '' ) ? $bytes : null;
}

/**
 * Whether the time for this request is up.
 *
 * @param array $c Context.
 * @return bool
 */
function wpshq_restore_late( $c ) {
	return microtime( true ) > $c['deadline'];
}

/**
 * Where a file of the site is or belongs: only what a backup can hold, by the same rules.
 *
 * @param array $c      Context.
 * @param mixed $root   Root id.
 * @param mixed $path   Path as it travels.
 * @param bool  $folder Whether it becomes a folder. A backup has a file named .git, but never a folder.
 * @return array{root: string, rel: string, full: string, dir: string, name: string}|null
 */
function wpshq_restore_target( $c, $root, $path, $folder = false ) {
	$dir = is_string( $root ) ? $c['site']['roots'][ $root ] ?? null : null;
	$rel = wpshq_backup_path_in( $path );
	if ( null === $dir || null === $rel || ( 'config' === $root && 'wp-config.php' !== $rel ) || '.maintenance' === $rel ) {
		return null;
	}
	$parts = explode( '/', $rel );
	$at    = $dir;
	foreach ( $parts as $i => $part ) {
		$at  .= '/' . $part;
		$last = count( $parts ) - 1 === $i;
		$why  = $last && ! $folder ? '' : wpshq_backup_left_out( $at, true, $c['site']['places'] );
		// A second WordPress is where the app decides: it may be one, or a file somebody left to hide a folder.
		if ( ( '' !== $why && 'other_site' !== $why ) || ( $last && '' !== wpshq_backup_left_out( $at, false, $c['site']['places'] ) ) ) {
			return null;
		}
	}
	$slash = (int) strrpos( $at, '/' );
	return array(
		'root' => $dir,
		'rel'  => $rel,
		'full' => $at,
		'dir'  => substr( $at, 0, $slash ),
		'name' => './' . substr( $at, $slash + 1 ),
	);
}

/**
 * Before anything is sent: can this be done here?
 *
 * @param array $c Context.
 * @return array
 */
function wpshq_restore_look( $c ) {
	$disk    = @lstat( $c['work'] );
	$folders = array();
	$apart   = array();
	foreach ( $c['site']['roots'] as $id => $dir ) {
		$stat = @stat( $dir . '/' );
		if ( 'config' !== $id && ! is_writable( $dir . '/' ) ) {
			$folders[] = $id;
		}
		// Between two disks a file is copied, not renamed.
		if ( 'config' !== $id && ( ! $stat || ! $disk || $stat['dev'] !== $disk['dev'] ) ) {
			$apart[] = $id;
		}
	}
	$db      = wpshq_restore_db( $c );
	$version = (string) wpshq_backup_query( $db, 'SELECT VERSION()' )->fetch_row()[0];
	$try     = array( wpshq_restore_table( $c, 'n', 0 ), wpshq_restore_table( $c, 'o', 0 ) );
	$rename  = true;
	try {
		// What the switch does, on a table of its own.
		wpshq_backup_query( $db, 'DROP TABLE IF EXISTS ' . $try[1] );
		wpshq_restore_progress( $c );
		wpshq_backup_query( $db, "RENAME TABLE $try[0] TO $try[1]" );
		wpshq_backup_query( $db, "RENAME TABLE $try[1] TO $try[0]" );
		wpshq_backup_query( $db, "INSERT INTO $try[0] VALUES (0, 0, 0, 0)" );
		wpshq_backup_query( $db, "DELETE FROM $try[0] WHERE t = 0" );
	} catch ( RuntimeException $e ) {
		$rename = false;
	}
	$free = function_exists( 'disk_free_space' ) ? @disk_free_space( $c['work'] ) : false;
	$post = wpshq_restore_bytes( (string) ini_get( 'post_max_size' ) );
	return array(
		'php'          => PHP_VERSION,
		'database'     => $version,
		'url'          => $c['site']['url'],
		'free'         => false === $free ? null : (int) $free,
		'not_writable' => $folders,
		'other_disk'   => $apart,
		'rename'       => $rename,
		'updating'     => wpshq_restore_someone_updates( $c ),
		'ties'         => wpshq_restore_ties( $db, wpshq_restore_site_tables( $c['site'], array_column( wpshq_backup_query( $db, 'SHOW TABLES' )->fetch_all(), 0 ) ) ),
		'zlib'         => function_exists( 'gzdecode' ),
		// Bytes one request may bring, as JSON.
		'body'         => $post > 0 ? min( $post, WPSHQ_RESTORE_BODY ) : WPSHQ_RESTORE_BODY,
		'time'         => time(),
	);
}

/**
 * Those of some tables that a restore of this site can replace.
 *
 * @param array    $site  From wpshq_restore_site().
 * @param string[] $names Tables.
 * @return string[]
 */
function wpshq_restore_site_tables( $site, $names ) {
	return array_values(
		array_filter(
			$names,
			function ( $name ) use ( $site ) {
				return ! in_array( $name, $site['others'], true ) && ! wpshq_restore_is_own_table( $name )
					&& ( str_starts_with( $name, $site['prefix'] ) || $name === $site['users'] || $name === $site['usermeta'] );
			}
		)
	);
}

/**
 * What a switch of tables would break: other tables whose foreign keys point to them would go on pointing to the old ones,
 * and triggers would go away with those. Only what this database user may see.
 *
 * @param mysqli   $db    Connection.
 * @param string[] $names The tables that are replaced.
 * @return array{tables: string[], triggers: array<int, array{name: string, table: string}>}
 */
function wpshq_restore_ties( $db, $names ) {
	$here = (string) wpshq_backup_query( $db, 'SELECT DATABASE()' )->fetch_row()[0];
	$ours = array_fill_keys( $names, true );
	$out  = array(
		'tables'   => array(),
		'triggers' => array(),
	);
	foreach ( wpshq_backup_query( $db, 'SELECT DISTINCT TABLE_SCHEMA, TABLE_NAME, REFERENCED_TABLE_NAME FROM information_schema.KEY_COLUMN_USAGE WHERE REFERENCED_TABLE_SCHEMA = DATABASE() ORDER BY TABLE_SCHEMA, TABLE_NAME' )->fetch_all() as list( $in, $table, $to ) ) {
		$name = $in === $here ? $table : $in . '.' . $table;
		if ( isset( $ours[ $to ] ) && ! isset( $ours[ $name ] ) && ! ( $in === $here && wpshq_restore_is_own_table( $table ) ) ) {
			$out['tables'][ $name ] = $name;
		}
	}
	$out['tables'] = array_values( $out['tables'] );
	foreach ( wpshq_backup_query( $db, 'SELECT TRIGGER_NAME, EVENT_OBJECT_TABLE FROM information_schema.TRIGGERS WHERE EVENT_OBJECT_SCHEMA = DATABASE() ORDER BY TRIGGER_NAME' )->fetch_all() as list( $name, $table ) ) {
		if ( isset( $ours[ $table ] ) ) {
			$out['triggers'][] = array(
				'name'  => $name,
				'table' => $table,
			);
		}
	}
	return $out;
}

/**
 * "8M" as a number of bytes.
 *
 * @param string $size From php.ini.
 * @return int
 */
function wpshq_restore_bytes( $size ) {
	$powers = array(
		'k' => 1,
		'm' => 2,
		'g' => 3,
	);
	return (int) $size * 1024 ** ( $powers[ strtolower( substr( trim( $size ), -1 ) ) ] ?? 0 );
}

/**
 * Which parts of files are already as the app has them. What time didn't allow is null.
 *
 * @param array $c     Context.
 * @param array $input items: r, p, at, len, sha256, and size, the whole file's. With id instead of r and p: of what was
 *                     sent for that line of the plan, which may be shorter still.
 * @return array
 */
function wpshq_restore_compare( $c, $input ) {
	$same = array();
	foreach ( array_slice( (array) ( $input['items'] ?? array() ), 0, 5000 ) as $item ) {
		if ( $same && wpshq_restore_late( $c ) ) {
			$same[] = null;
			continue;
		}
		$sent   = is_int( $item['id'] ?? null ) && $item['id'] > 0;
		$full   = $sent ? wpshq_restore_kept( $c, $item['id'], 'part' ) : '';
		$target = $sent ? array(
			'dir'  => $c['work'],
			'name' => './' . basename( $full ),
			'full' => $full,
		) : wpshq_restore_target( $c, $item['r'] ?? null, $item['p'] ?? null );
		$same[] = null !== $target && true === wpshq_backup_in(
			$target['dir'],
			function () use ( $target, $item, $sent ) {
				if ( 'file' !== wpshq_backup_kind( @lstat( $target['name'] ) ) ) {
					return false; // A pipe would wait for ever.
				}
				$file = wpshq_backup_open( $target['name'], $target['full'], 'rbn' );
				if ( is_string( $file ) ) {
					return false;
				}
				$stat = fstat( $file );
				$hash = hash_init( 'sha256' );
				fseek( $file, (int) $item['at'] );
				$read = hash_update_stream( $hash, $file, (int) $item['len'] );
				fclose( $file );
				return $stat && ( $sent ? $stat['size'] <= (int) $item['size'] : $stat['size'] === (int) $item['size'] ) && $read === (int) $item['len'] && hash_equals( hash_final( $hash ), (string) $item['sha256'] );
			}
		);
	}
	return array( 'same' => $same );
}

/**
 * Path of something in the working folder.
 *
 * @param array      $c   Context.
 * @param int|string $id  A line of the plan, or a name.
 * @param string     $end part (new), old, or aside.
 * @return string
 */
function wpshq_restore_kept( $c, $id, $end ) {
	return $c['work'] . '/' . ( is_int( $id ) ? sprintf( '%06d', $id ) : $id ) . '.' . $end;
}

/**
 * Takes in pieces: of files, by their line in the plan, of the plan itself ("files", "tables") and of rows ("s1").
 *
 * @param array $c     Context.
 * @param array $input items: id, at, size (the whole file's), data, gz, sha256.
 * @return array
 * @throws WPSHQ_Restore_Stop When a piece can't be stored.
 */
function wpshq_restore_put( $c, $input ) {
	wpshq_restore_before_switch( $c );
	$done = 0;
	foreach ( (array) ( $input['items'] ?? array() ) as $item ) {
		$id = $item['id'] ?? null;
		if ( is_int( $id ) ? $id < 1 : ! is_string( $id ) || ! preg_match( '/^(files|tables|s\d{1,9})$/D', $id ) ) {
			throw new WPSHQ_Restore_Stop( 'bad_request' );
		}
		$bytes = wpshq_restore_unpack( $item );
		if ( null === $bytes ) {
			throw new WPSHQ_Restore_Stop( 'broken_piece', (string) $id );
		}
		// What was checked for the switch may be another file now.
		if ( is_file( $c['work'] . '/journal' ) && ! unlink( $c['work'] . '/journal' ) ) {
			throw new WPSHQ_Restore_Stop( 'not_writable' );
		}
		$full = wpshq_restore_kept( $c, $id, 'part' );
		if ( is_dir( $full ) ) {
			rmdir( $full ); // Made for another plan.
		}
		$error = wpshq_backup_in(
			$c['work'],
			function () use ( $full, $item, $bytes ) {
				return wpshq_restore_write( './' . basename( $full ), $full, (int) $item['at'], (int) $item['size'], $bytes );
			}
		);
		if ( '' !== $error ) {
			throw new WPSHQ_Restore_Stop( $error ?? 'not_allowed', (string) $id );
		}
		++$done;
	}
	return array( 'done' => $done );
}

/**
 * Writes a piece into a file of the folder PHP stands in, and reads it back.
 *
 * @param string $name  "./" and its name.
 * @param string $full  Its whole path.
 * @param int    $at    Where the piece belongs.
 * @param int    $size  How big the whole file gets.
 * @param string $bytes The piece.
 * @return string An error, or ''.
 */
function wpshq_restore_write( $name, $full, $at, $size, $bytes ) {
	$kind = wpshq_backup_kind( @lstat( $name ) );
	if ( '' !== $kind && 'file' !== $kind ) {
		return 'not_allowed';
	}
	// "x" never follows a link that appears in this moment.
	$file = wpshq_backup_open( $name, $full, '' === $kind ? 'x+b' : 'r+b' );
	if ( is_string( $file ) ) {
		return 'not_allowed' === $file ? $file : 'not_writable';
	}
	$stat  = fstat( $file );
	$end   = $at + strlen( $bytes );
	$error = '';
	if ( ! $stat || 1 !== $stat['nlink'] ) {
		$error = 'not_allowed'; // Another name of a file somewhere else.
	} elseif ( $at < 0 || $at > $stat['size'] || $end > $size ) {
		$error = 'bad_position';
	} elseif ( 0 !== fseek( $file, $at ) || strlen( $bytes ) !== fwrite( $file, $bytes ) || ! fflush( $file ) || ! ftruncate( $file, $end ) ) {
		$error = 'disk_full';
	} else {
		fseek( $file, $at );
		$hash = hash_init( 'sha256' );
		hash_update_stream( $hash, $file, strlen( $bytes ) );
		$error = hash_final( $hash ) === hash( 'sha256', $bytes ) ? '' : 'disk_full';
	}
	fclose( $file );
	return $error;
}

/**
 * The state of the switch.
 *
 * @param array $c Context.
 * @return array{phase: string, at: int, since: int} Phase: "0" nothing switched, "F" on the way, "S" switched, "R" on the way
 *                                                   back, "U" back, "K" and "X" cleaning up; at: lines of the plan that are ready.
 */
function wpshq_restore_journal( $c ) {
	$text = (string) @file_get_contents( $c['work'] . '/journal', false, null, 0, WPSHQ_RESTORE_HEAD );
	return array(
		'phase' => '' === $text ? '0' : $text[0],
		'since' => (int) substr( $text, 1, 12 ),
		'at'    => max( 0, (int) @filesize( $c['work'] . '/journal' ) - WPSHQ_RESTORE_HEAD ),
	);
}
// The journal's first line: the phase and when the site was switched. After it one letter per line of the plan.
const WPSHQ_RESTORE_HEAD = 16;

/**
 * Nothing may be sent once the switch has begun.
 *
 * @param array $c Context.
 * @throws WPSHQ_Restore_Stop When it has.
 */
function wpshq_restore_before_switch( $c ) {
	if ( '0' !== wpshq_restore_journal( $c )['phase'] ) {
		throw new WPSHQ_Restore_Stop( 'switched' );
	}
}

/**
 * A quoted table name of this restore: "n" for new tables, "o" for the ones they replaced. Table 0 counts what is loaded.
 *
 * @param array  $c Context.
 * @param string $kind n or o.
 * @param int    $i    Its place in the plan.
 * @return string
 */
function wpshq_restore_table( $c, $kind, $i ) {
	return '`wpshq' . $kind . '_' . $c['id'] . '_' . $i . '`';
}

/**
 * Whether a name is one of a restore's own tables.
 *
 * @param string $name Table.
 * @return bool
 */
function wpshq_restore_is_own_table( $name ) {
	return (bool) preg_match( '/^wpshq[no]_[0-9a-f]{8}_\d+$/iD', $name );
}

/**
 * Makes the table that counts what is loaded: per table the last segment, its rows, and 1 while rows are on their way that
 * can't be taken back, 2 when it is complete.
 *
 * @param array $c Context.
 */
function wpshq_restore_progress( $c ) {
	if ( ! empty( $c['site']['hand'] ) ) {
		touch( $c['work'] . '/filled' );
	}
	wpshq_backup_query( $c['db'], 'CREATE TABLE IF NOT EXISTS ' . wpshq_restore_table( $c, 'n', 0 ) . ' (t INT PRIMARY KEY, seq INT NOT NULL, loaded BIGINT NOT NULL, state INT NOT NULL)' );
}

/**
 * The plan's tables: 1, 2, 3 and so on, each this site's own.
 *
 * @param array $c Context.
 * @return array<int, array{name: string, gone: bool, made: bool}> Gone: it is not in the backup and is moved out of the way.
 *         Made: that would end the sign-ins of a site that stays, so the switch makes a new one for them.
 * @throws WPSHQ_Restore_Stop When one is not this site's.
 */
function wpshq_restore_tables( $c ) {
	$text = @file_get_contents( wpshq_restore_kept( $c, 'tables', 'part' ) );
	$list = false === $text ? array() : json_decode( $text, true );
	$list = is_array( $list ) ? $list : array( null );
	$gone = array_column( array_filter( $list, fn( $entry ) => ! empty( $entry['gone'] ) ), 'name' );
	$out  = array();
	foreach ( $list as $entry ) {
		$name = $entry['name'] ?? null;
		if ( ! is_string( $name ) || '' === $name || strlen( $name ) > 256 || in_array( $name, array_column( $out, 'name' ), true ) || ! wpshq_restore_site_tables( $c['site'], array( $name ) ) ) {
			throw new WPSHQ_Restore_Stop( 'not_allowed', is_string( $name ) ? $name : '' );
		}
		$goes = ! empty( $entry['gone'] );
		$made = $goes && wpshq_backup_is_sign_ins( $name ) && ! in_array( substr( $name, 0, -strlen( 'cm_mcp_oauth_tokens' ) ) . 'options', $gone, true );

		$out[ count( $out ) + 1 ] = array(
			'name' => $name,
			'gone' => $goes && ! $made,
			'made' => $made,
		);
	}
	return $out;
}

/**
 * Loads a table of the backup into a new one: segment 0 is its structure, 1 and on are its rows, "count" closes it.
 *
 * @param array $c     Context.
 * @param array $input table, seq, and structure and session, or data, gz and sha256, or part (a file from "put"), or count.
 * @return array{next: int, done?: bool}
 * @throws WPSHQ_Restore_Stop When it can't be loaded, with its name.
 */
function wpshq_restore_rows( $c, $input ) {
	wpshq_restore_before_switch( $c );
	$i      = (int) ( $input['table'] ?? 0 );
	$tables = wpshq_restore_tables( $c );
	if ( ! isset( $tables[ $i ] ) || $tables[ $i ]['gone'] ) {
		throw new WPSHQ_Restore_Stop( 'bad_request' );
	}
	$db = wpshq_restore_db( $c );
	try {
		wpshq_restore_progress( $c );
		return wpshq_restore_load( $c, $db, $tables, $i, $input );
	} catch ( RuntimeException $e ) {
		$codes = array(
			1115 => 'unknown_charset',
			1273 => 'unknown_collation',
			1286 => 'unknown_engine',
			1031 => 'row_format',
			1118 => 'row_format',
			1478 => 'row_format',
		);
		if ( 1005 === $e->getCode() && str_contains( $db->error, 'errno: 140' ) ) {
			$codes[1005] = 'row_format'; // MariaDB's "wrong create options"
		}
		throw new WPSHQ_Restore_Stop( $codes[ $e->getCode() ] ?? wpshq_restore_database_error( $e->getCode() ), $tables[ $i ]['name'], $e->getCode() );
	} catch ( WPSHQ_Restore_Stop $e ) {
		$e->at = $tables[ $i ]['name'];
		throw $e;
	}
}

/**
 * The work of wpshq_restore_rows().
 *
 * @param array  $c      Context.
 * @param mysqli $db     Connection.
 * @param array  $tables From wpshq_restore_tables().
 * @param int    $i      The table.
 * @param array  $input  The request.
 * @return array
 * @throws WPSHQ_Restore_Stop When something is not as a backup writes it.
 */
function wpshq_restore_load( $c, $db, $tables, $i, $input ) {
	$name  = $tables[ $i ]['name'];
	$new   = wpshq_restore_table( $c, 'n', $i );
	$count = wpshq_restore_table( $c, 'n', 0 );
	$seq   = (int) ( $input['seq'] ?? 0 );
	$row   = wpshq_backup_query( $db, "SELECT seq, loaded, state FROM $count WHERE t = $i" )->fetch_row();
	if ( $row && 1 === (int) $row[2] ) {
		$row = null; // Cut off between rows that can't be taken back: begin the table again.
	}
	$next = $row ? (int) $row[0] + 1 : 0;
	if ( $seq !== $next ) {
		return array( 'next' => $next );
	}
	if ( 0 === $seq ) {
		if ( ( $input['session'] ?? null ) !== WPSHQ_BACKUP_SESSION ) {
			throw new WPSHQ_Restore_Stop( 'unknown_session' );
		}
		$sql = wpshq_restore_structure( $c, $db, (string) ( $input['structure'] ?? '' ), $tables, $i );
		wpshq_backup_query( $db, "DELETE FROM $count WHERE t = $i" );
		wpshq_backup_query( $db, "DROP TABLE IF EXISTS $new" );
		wpshq_backup_query( $db, $sql );
		// Some servers put another engine or row format in place of one they don't know, and only mention it.
		foreach ( wpshq_backup_query( $db, 'SHOW WARNINGS' )->fetch_all() as $warning ) {
			if ( in_array( (int) $warning[1], array( 1266, 1478 ), true ) ) {
				throw new WPSHQ_Restore_Stop( 1266 === (int) $warning[1] ? 'unknown_engine' : 'row_format', '', (int) $warning[1] );
			}
		}
		wpshq_backup_query( $db, "INSERT INTO $count VALUES ($i, 0, 0, 0)" );
		return array( 'next' => 1 );
	}
	if ( isset( $input['count'] ) ) {
		// Its own query, so that a slow count doesn't undo what is loaded.
		$there = (int) wpshq_backup_query( $db, "SELECT COUNT(*) FROM $new" )->fetch_row()[0];
		if ( (int) $row[1] !== (int) $input['count'] || $there !== (int) $input['count'] ) {
			throw new WPSHQ_Restore_Stop( 'row_count' );
		}
		wpshq_backup_query( $db, "UPDATE $count SET state = 2 WHERE t = $i" );
		return array(
			'next' => $next,
			'done' => true,
		);
	}
	$part = isset( $input['part'] ) ? 's' . (int) $input['part'] : null;
	if ( null === $part ) {
		$bytes = wpshq_restore_unpack( $input );
		if ( null === $bytes ) {
			throw new WPSHQ_Restore_Stop( 'broken_piece' );
		}
		$lines = fopen( 'php://memory', 'w+b' );
		fwrite( $lines, $bytes );
		rewind( $lines );
		unset( $bytes );
	} else {
		$lines = fopen( wpshq_restore_kept( $c, $part, 'part' ), 'rb' );
		if ( ! $lines ) {
			throw new WPSHQ_Restore_Stop( 'missing_part' );
		}
	}
	$engine = (string) wpshq_backup_query( $db, "SELECT ENGINE FROM information_schema.TABLES WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = '" . trim( $new, '`' ) . "'" )->fetch_row()[0];
	$whole  = 'innodb' === strtolower( $engine );
	if ( $whole ) {
		wpshq_backup_query( $db, 'START TRANSACTION' );
	} else {
		wpshq_backup_query( $db, "UPDATE $count SET state = 1 WHERE t = $i" );
	}
	$loaded = 0;
	$head   = 'INSERT INTO ' . wpshq_backup_name( $name );
	while ( false !== ( $line = fgets( $lines ) ) ) { // phpcs:ignore Generic.CodeAnalysis.AssignmentInCondition
		if ( ! wpshq_restore_is_insert( $line, $head ) ) {
			throw new WPSHQ_Restore_Stop( 'not_allowed' );
		}
		wpshq_backup_query( $db, 'INSERT INTO ' . $new . substr( $line, strlen( $head ), -2 ) );
		$loaded += $db->affected_rows;
	}
	fclose( $lines );
	wpshq_backup_query( $db, "UPDATE $count SET seq = $seq, loaded = loaded + $loaded, state = 0 WHERE t = $i" );
	if ( $whole ) {
		wpshq_backup_query( $db, 'COMMIT' );
	}
	if ( null !== $part ) {
		unlink( wpshq_restore_kept( $c, $part, 'part' ) );
	}
	return array( 'next' => $next + 1 );
}

/**
 * Whether a line is one INSERT as a backup writes it, with written-out values and nothing else.
 *
 * @param string $line Line, with its line feed.
 * @param string $head INSERT INTO and the table's name.
 * @return bool
 */
function wpshq_restore_is_insert( $line, $head ) {
	if ( ! str_starts_with( $line, $head . ' (' ) || ! preg_match( '/\G(?:`(?:[^`]++|``)*+`(?:,(?=`)|(?=\))))*+\) VALUES \(/A', $line, $found, 0, strlen( $head ) + 2 ) ) {
		return false;
	}
	$at = strlen( $head ) + 2 + strlen( $found[0] );
	if ( ')' === ( $line[ $at ] ?? '' ) ) {
		return preg_match( '/\G\)(?:,\(\))*+;\n$/AD', $line, $found, 0, $at ) > 0; // A table of generated columns only.
	}
	while ( true ) {
		if ( "'" === ( $line[ $at ] ?? '' ) ) {
			++$at;
			while ( true ) {
				$at += strcspn( $line, "'\\", $at );
				if ( "'" === ( $line[ $at ] ?? '' ) ) {
					++$at;
					break;
				}
				if ( ! isset( $line[ $at + 1 ] ) ) {
					return false;
				}
				$at += 2;
			}
		} elseif ( preg_match( "/\\G(?:_[a-z0-9]++ )?X'/A", $line, $found, 0, $at ) ) {
			$at += strlen( $found[0] );
			$hex = strspn( $line, '0123456789abcdef', $at );
			$at += $hex + 1;
			if ( $hex % 2 || "'" !== ( $line[ $at - 1 ] ?? '' ) ) {
				return false;
			}
		} elseif ( preg_match( '/\G(?:NULL|-?\d++(?:\.\d++)?(?:e[+-]?\d++)?)/Ai', $line, $found, 0, $at ) ) {
			$at += strlen( $found[0] );
		} else {
			return false;
		}
		if ( ',' === ( $line[ $at ] ?? '' ) ) {
			++$at;
		} elseif ( ')' === ( $line[ $at ] ?? '' ) ) {
			if ( ";\n" === substr( $line, $at + 1 ) ) {
				return true;
			}
			if ( ',(' !== substr( $line, $at + 1, 2 ) ) {
				return false;
			}
			$at += 3;
		} else {
			return false;
		}
	}
}

/**
 * The CREATE TABLE of a backup for the new name. Foreign keys lose their names where only one table in a database can
 * have them, and point to the new tables; the switch renames both ends.
 *
 * @param array  $c      Context.
 * @param mysqli $db     Connection.
 * @param string $sql    As SHOW CREATE TABLE said it.
 * @param array  $tables From wpshq_restore_tables().
 * @param int    $i      The table.
 * @return string
 * @throws WPSHQ_Restore_Stop When it says more than what a table looks like.
 */
function wpshq_restore_structure( $c, $db, $sql, $tables, $i ) {
	preg_match_all( "/'(?:[^'\\\\]++|\\\\.)*+'|`(?:[^`]++|``)*+`|[^'`\"]++/s", $sql, $found );
	$parts = $found[0];
	$plain = '';
	foreach ( $parts as $part ) {
		$plain .= "'" === $part[0] || '`' === $part[0] ? '?' : $part;
	}
	if ( implode( '', $parts ) !== $sql || ! str_starts_with( $sql, 'CREATE TABLE ' . wpshq_backup_name( $tables[ $i ]['name'] ) . ' (' )
		|| preg_match( '/;|--|#|\/\*(?!!\d{5,6}\b)|\b(?:SELECT|DIRECTORY|CONNECTION|UNION|LOAD_FILE)\b|^CREATE TABLE\b.*\bTABLE\b/is', $plain ) ) {
		throw new WPSHQ_Restore_Stop( 'not_allowed' );
	}
	$parts[1] = wpshq_restore_table( $c, 'n', $i );
	// Where names have to be the only ones in a database: of foreign keys, on MySQL of checks too. MariaDB has them by table since 12.1.
	$maria    = preg_match( '/(\d+\.\d+)\.\d+-mariadb/i', (string) $db->server_info, $version );
	$by_table = $maria && version_compare( $version[1], '12.1', '>=' );
	$checks   = $maria ? '' : '|CHECK';
	$names    = array();
	foreach ( $tables as $n => $table ) {
		$names[ wpshq_backup_name( $table['name'] ) ] = wpshq_restore_table( $c, 'n', $n );
	}
	foreach ( $parts as $n => $part ) {
		if ( ! $by_table && preg_match( '/\bCONSTRAINT $/D', $part ) && preg_match( '/^ (?:FOREIGN KEY' . $checks . ')\b/', $parts[ $n + 2 ] ?? '' ) ) {
			$parts[ $n ]     = substr( $part, 0, -strlen( 'CONSTRAINT ' ) );
			$parts[ $n + 1 ] = '';
		} elseif ( preg_match( '/\bREFERENCES $/D', $part ) && ! str_starts_with( $parts[ $n + 2 ] ?? '', '.' ) ) {
			$parts[ $n + 1 ] = $names[ $parts[ $n + 1 ] ] ?? $parts[ $n + 1 ];
		}
	}
	return implode( '', $parts );
}

/**
 * How this restore signs its maintenance page. Many servers show that file to anybody, so without the folder's name.
 *
 * @param array $c Context.
 * @return string
 */
function wpshq_restore_mine( $c ) {
	return 'wpshq ' . md5( basename( $c['work'] ) );
}

/**
 * Whether somebody else has the site in maintenance now: an update is running.
 *
 * @param array $c Context.
 * @return bool
 */
function wpshq_restore_someone_updates( $c ) {
	$file = $c['site']['roots']['wordpress'] . '/.maintenance';
	clearstatcache();
	$text = (string) @file_get_contents( $file );
	// WordPress itself ignores the file after ten minutes.
	return '' !== $text && ! str_contains( $text, wpshq_restore_mine( $c ) ) && @filemtime( $file ) > time() - 600;
}

/**
 * Where the restore is, how many lines of the plan there are, and, once the site is switched, what it gained since.
 *
 * @param array $c Context.
 * @return array
 */
function wpshq_restore_state( $c ) {
	$journal = wpshq_restore_journal( $c );
	$free    = function_exists( 'disk_free_space' ) ? @disk_free_space( $c['work'] ) : false;
	$login   = true;
	$gained  = null;
	if ( 'S' === $journal['phase'] ) {
		try {
			$gained = wpshq_restore_gained( wpshq_restore_db( $c ), $c['site'], $journal['since'] );
		} catch ( WPSHQ_Restore_Stop $e ) {
			$login = 'need_login' !== $e->getMessage();
			if ( $login ) {
				throw $e;
			}
		}
	}
	return array(
		'phase'   => $journal['phase'],
		'since'   => $journal['since'],
		'expires' => wpshq_restore_ends( WPSHQ_RESTORE_EXPIRES, $c['work'] ),
		'time'    => time(),
		'free'    => false === $free ? null : (int) $free,
		'good'    => 'S' === $journal['phase'] && is_file( $c['work'] . '/good' ),
		'gained'  => $gained,
	) + ( $login ? array() : array( 'need_login' => true ) ); // Where it is can be told without.
}

/**
 * The app says whether it found the site well after the switch. Only then may the restore end by itself.
 *
 * @param array $c     Context.
 * @param array $input is.
 * @return array
 * @throws WPSHQ_Restore_Stop When the site is not switched.
 */
function wpshq_restore_good( $c, $input ) {
	if ( 'S' !== wpshq_restore_journal( $c )['phase'] ) {
		throw new WPSHQ_Restore_Stop( 'not_switched' );
	}
	$file = $c['work'] . '/good';
	if ( true === ( $input['is'] ?? null ) ? ! touch( $file ) : is_file( $file ) && ! unlink( $file ) ) {
		throw new WPSHQ_Restore_Stop( 'not_writable' );
	}
	return array( 'done' => true );
}

/**
 * Which of some files an undo leaves as they are: those the restore neither replaced nor removed nor put in a new folder.
 *
 * @param array $c     Context.
 * @param array $input items: r and p.
 * @return array
 */
function wpshq_restore_stays( $c, $input ) {
	$ours = array(); // true: with all that is in it.
	$plan = @fopen( wpshq_restore_kept( $c, 'files', 'part' ), 'rb' );
	$n    = 0;
	while ( $plan && false !== ( $line = fgets( $plan ) ) ) { // phpcs:ignore Generic.CodeAnalysis.AssignmentInCondition
		$line = json_decode( $line, true );
		++$n;
		// A folder that was there before the switch only holds what other lines say.
		if ( 'dir' !== $line['k'] || '' === wpshq_restore_kind( wpshq_restore_kept( $c, $n, 'part' ) ) ) {
			$ours[ $line['r'] . '/' . wpshq_backup_path_in( $line['p'] ) ] = 'file' !== $line['k'];
		}
	}
	$out = array();
	foreach ( array_slice( (array) ( $input['items'] ?? array() ), 0, 20000 ) as $item ) {
		$path  = is_string( $item['r'] ?? null ) && isset( $c['site']['roots'][ $item['r'] ] ) ? $item['r'] . '/' . wpshq_backup_path_in( $item['p'] ?? null ) : '';
		$stays = ! isset( $ours[ $path ] );
		foreach ( '' === $path ? array() : $c['site']['made'] ?? array() as $dir ) { // wpshq_restore_sweep()
			$stays = $stays && ! wpshq_backup_inside( $c['site']['roots'][ $item['r'] ] . substr( $path, strlen( $item['r'] ) ), $dir );
		}
		$up = dirname( $path );
		while ( $stays && str_contains( $up, '/' ) ) {
			$stays = empty( $ours[ $up ] );
			$up    = dirname( $up );
		}
		$out[] = $stays;
	}
	return array( 'stays' => $out );
}

/**
 * What the site gained since a moment: a restore, or undoing one, loses it. What WordPress makes itself, such as menus,
 * templates and styles, is no post to anybody and isn't counted; types of plugins and themes are. Of a network: of all its
 * sites.
 *
 * WordPress dates a draft anew each time it is saved, so an older one that was changed counts as new.
 *
 * @param mysqli $db    Connection.
 * @param array  $site  prefix, users, usermeta and multisite.
 * @param int    $since Unix time.
 * @param int    $last  The highest user id of that moment, when it is known: people can be imported with an older date.
 * @return array{posts: int, media: int, changed: int, comments: int, orders: int, users: int, admins: string[]} Changed: posts,
 *               pages and media files that were there before. Admins: those of the users.
 */
function wpshq_restore_gained( $db, $site, $since, $last = 0 ) {
	$count = function ( $table, $where ) use ( $db ) {
		try {
			return (int) wpshq_backup_query( $db, 'SELECT COUNT(*) FROM ' . wpshq_backup_name( $table ) . ' WHERE ' . $where )->fetch_row()[0];
		} catch ( RuntimeException $e ) {
			return 0; // Not every site has every table.
		}
	};
	$out   = array_fill_keys( array( 'posts', 'media', 'changed', 'comments', 'orders' ), 0 );
	// shortcut: a few queries for each site of a network, in one request; count over several requests if one has thousands.
	foreach ( wpshq_restore_prefixes( $site, array_keys( wpshq_restore_there( $db ) ) ) as $prefix ) {
		foreach ( wpshq_restore_gained_by( $db, $prefix, $since, $count ) as $what => $n ) {
			$out[ $what ] += $n;
		}
	}
	$new = 'user_registered >= ' . "'" . gmdate( 'Y-m-d H:i:s', $since ) . "'" . ( $last > 0 ? ' OR ID > ' . (int) $last : '' );
	return $out + array(
		'users'  => $count( $site['users'], $new ),
		'admins' => array_column( wpshq_restore_administrators( $db, $site, $new ), 'login' ),
	);
}

/**
 * The part of wpshq_restore_gained() that each site of a network has for itself.
 *
 * @param mysqli   $db     Connection.
 * @param string   $prefix The site's prefix.
 * @param int      $since  Unix time.
 * @param callable $count  Rows of a table.
 * @return array<string, int>
 */
function wpshq_restore_gained_by( $db, $prefix, $since, $count ) {
	$ahead = wpshq_restore_clock( $db, $prefix, $since );
	$since = "'" . gmdate( 'Y-m-d H:i:s', $since ) . "'";
	$posts = $prefix . 'posts';
	// A draft has no date in UTC, only one by the site's clock, and one that was saved only once was not even modified in UTC.
	// The zero date isn't named: a strict server refuses it.
	$saved = "IF(post_modified_gmt < '1000-01-01', post_modified - INTERVAL $ahead SECOND, post_modified_gmt) >= $since";
	$ahead = "IF(post_modified_gmt < '1000-01-01', $ahead, TIMESTAMPDIFF(SECOND, post_modified_gmt, post_modified))";
	$dated = "IF(post_date_gmt < '1000-01-01', post_date - INTERVAL $ahead SECOND, post_date_gmt) >= $since";
	$media = "post_type = 'attachment' AND $saved";
	$post  = "$saved AND post_status NOT IN ('auto-draft', 'inherit') AND post_type NOT IN ('attachment', 'revision', 'nav_menu_item', 'custom_css', 'customize_changeset', 'oembed_cache', 'user_request', 'wp_block', 'wp_template', 'wp_template_part', 'wp_global_styles', 'wp_navigation', 'wp_font_family', 'wp_font_face', 'shop_order', 'shop_order_refund', 'shop_order_placehold', 'scheduled-action')";
	return array(
		'posts'    => $count( $posts, "$post AND $dated" ),
		'media'    => $count( $posts, "$media AND $dated" ),
		'changed'  => $count( $posts, "(($post) OR ($media)) AND ($dated) IS NOT TRUE" ),
		'comments' => $count( $prefix . 'comments', "comment_date_gmt >= $since AND comment_type IN ('', 'comment', 'review', 'pingback', 'trackback')" ),
		// WooCommerce keeps orders in one of two places, or in both.
		'orders'   => max(
			$count( $posts, "post_type = 'shop_order' AND post_date_gmt >= $since AND post_status <> 'auto-draft'" ),
			$count( $prefix . 'wc_orders', "type = 'shop_order' AND date_created_gmt >= $since AND status <> 'auto-draft'" )
		),
	);
}

/**
 * The prefixes of a site: its own, and on a network that of each other site, by the tables there are. Also of one that was
 * deleted: WordPress leaves the tables of plugins behind, and gives the number again after a restore.
 *
 * @param array    $site  prefix and multisite.
 * @param string[] $names Tables, quoted or not.
 * @return string[]
 */
function wpshq_restore_prefixes( $site, $names ) {
	$out = array( $site['prefix'] );
	foreach ( empty( $site['multisite'] ) ? array() : $names as $name ) {
		if ( preg_match( '/^`?(' . preg_quote( $site['prefix'], '/' ) . '\d+_)(?:options|cm_mcp_oauth_tokens|cm_ai_log)`?$/D', (string) $name, $found ) && ! in_array( $found[1], $out, true ) ) {
			$out[] = $found[1];
		}
	}
	return $out;
}

/**
 * How many seconds the site's clock is ahead of UTC at a moment.
 *
 * @param mysqli $db     Connection.
 * @param string $prefix The site's prefix.
 * @param int    $at     Unix time.
 * @return int
 */
function wpshq_restore_clock( $db, $prefix, $at ) {
	try {
		$rows = wpshq_backup_query( $db, 'SELECT option_name, option_value FROM ' . wpshq_backup_name( $prefix . 'options' ) . " WHERE option_name IN ('timezone_string', 'gmt_offset')" );
		$set  = array_column( $rows->fetch_all(), 1, 0 );
		if ( ! empty( $set['timezone_string'] ) ) {
			return ( new DateTimeZone( $set['timezone_string'] ) )->getOffset( new DateTime( '@' . (int) $at ) );
		}
		return (int) ( (float) ( $set['gmt_offset'] ?? 0 ) * 3600 );
	} catch ( Exception $e ) {
		return 0; // No such table, or a zone PHP doesn't know.
	}
}

/**
 * Who may manage the site; of a network: those who may manage it, and the administrators of each of its sites. Read from the
 * tables: a plugin that hides a user from WordPress' lists can't hide one here.
 *
 * @param mysqli $db    Connection.
 * @param array  $site  prefix, users, usermeta and multisite.
 * @param string $where Of which users.
 * @return array<int, array{id: int, login: string}>
 */
function wpshq_restore_administrators( $db, $site, $where = '1' ) {
	$users = wpshq_backup_name( $site['users'] );
	$meta  = wpshq_backup_name( $site['usermeta'] );
	$there = wpshq_restore_there( $db );
	$out   = array();
	foreach ( wpshq_restore_prefixes( $site, array_keys( $there ) ) as $prefix ) {
		$caps = wpshq_backup_quote( $prefix . 'capabilities' );
		try {
			$roles = wpshq_restore_roles( $db, $prefix, wpshq_backup_name( $prefix . 'options' ) );
			// Most people of a shop are customers: only those whose value has the word of a role or right that counts are read.
			$words = array( 'manage_options' );
			foreach ( $roles as $role => $can ) {
				if ( ! empty( $can['manage_options'] ) ) {
					$words[] = (string) $role;
				}
			}
			$like = array();
			foreach ( $words as $word ) {
				$like[] = 'INSTR(meta_value, ' . wpshq_backup_quote( $word ) . ')';
			}
			$rows = wpshq_backup_query( $db, "SELECT ID, user_login, meta_value FROM $users JOIN $meta ON user_id = ID WHERE meta_key = $caps AND (" . implode( ' OR ', $like ) . ") AND ($where) ORDER BY ID" );
			foreach ( $rows->fetch_all() as list( $id, $login, $has ) ) {
				$has = @unserialize( (string) $has, array( 'allowed_classes' => false ) ); // phpcs:ignore WordPress.PHP.DiscouragedPHPFunctions.serialize_unserialize -- how WordPress stores them; no classes
				if ( isset( wpshq_restore_caps( $roles, is_array( $has ) ? $has : array() )['manage_options'] ) ) {
					$out[ (int) $id ] = (string) $login;
				}
			}
		} catch ( RuntimeException $e ) {
			continue; // As above.
		}
	}
	$super = array_map( 'wpshq_backup_quote', array_map( 'strval', array_keys( wpshq_restore_super( $db, $site, $there ) ) ) );
	try {
		foreach ( $super ? wpshq_backup_query( $db, "SELECT ID, user_login FROM $users WHERE user_login IN (" . implode( ', ', $super ) . ") AND ($where)" )->fetch_all() : array() as list( $id, $login ) ) {
			$out[ (int) $id ] = (string) $login;
		}
	} catch ( RuntimeException $e ) {
		return array();
	}
	ksort( $out );
	return array_map(
		fn( $id, $login ) => array(
			'id'    => $id,
			'login' => $login,
		),
		array_keys( $out ),
		$out
	);
}

/**
 * Who may manage a network, by login. They have every right on all of its sites. A list in wp-config.php isn't seen here.
 *
 * @param mysqli              $db    Connection.
 * @param array               $site  prefix and multisite.
 * @param array<string, true> $there From wpshq_restore_there().
 * @param string|null         $table Another table than the one in use, quoted.
 * @return array<string, true>
 */
function wpshq_restore_super( $db, $site, $there, $table = null ) {
	$table = $table ?? wpshq_backup_name( $site['prefix'] . 'sitemeta' );
	$out   = array();
	foreach ( ! empty( $site['multisite'] ) && isset( $there[ $table ] ) ? wpshq_backup_query( $db, "SELECT meta_value FROM $table WHERE meta_key = 'site_admins'" )->fetch_all() : array() as list( $list ) ) {
		$list = @unserialize( (string) $list, array( 'allowed_classes' => false ) ); // phpcs:ignore WordPress.PHP.DiscouragedPHPFunctions.serialize_unserialize -- as above
		$out += array_fill_keys( array_filter( is_array( $list ) ? $list : array(), 'is_string' ), true );
	}
	return $out;
}

/**
 * Notes where the switch is, before anything else happens. A table and a file already renamed are found by looking.
 *
 * @param array  $c     Context.
 * @param string $phase See wpshq_restore_journal().
 * @throws WPSHQ_Restore_Stop When it can't be written.
 */
function wpshq_restore_phase( $c, $phase ) {
	$journal = wpshq_restore_journal( $c );
	$since   = in_array( $phase, array( 'S', 'U' ), true ) && $phase !== $journal['phase'] ? time() : $journal['since'];
	$file    = fopen( $c['work'] . '/journal', 'cb' );
	$line    = $phase . sprintf( '%012d', $since ) . "  \n";
	if ( ! $file || strlen( $line ) !== fwrite( $file, $line ) || ! fsync( $file ) ) {
		throw new WPSHQ_Restore_Stop( 'not_writable' );
	}
	fclose( $file );
}

/**
 * Notes a line of the plan: "b" begun, "d" done, "r" begun backwards, "u" undone. One byte in a file that is already as
 * long as it gets, so a full disk can't stop a switch half way.
 *
 * @param array  $c      Context.
 * @param int    $n      Line, from 1.
 * @param string $letter Letter.
 * @throws WPSHQ_Restore_Stop When it can't be written.
 */
function wpshq_restore_mark( $c, $n, $letter ) {
	$file = fopen( $c['work'] . '/journal', 'r+b' );
	if ( ! $file || 0 !== fseek( $file, WPSHQ_RESTORE_HEAD + $n - 1 ) || 1 !== fwrite( $file, $letter ) || ! fflush( $file ) ) {
		throw new WPSHQ_Restore_Stop( 'not_writable' );
	}
	fclose( $file );
}

/**
 * WordPress' own maintenance page, which WordPress drops by itself after ten minutes. Only a page of this restore is removed.
 *
 * @param array $c       Context.
 * @param bool  $on      On, or off.
 * @param int   $seconds When WordPress is to drop it, if nobody comes back to take it away.
 * @throws WPSHQ_Restore_Stop When it can't be shown.
 */
function wpshq_restore_maintenance( $c, $on, $seconds = 600 ) {
	$file = $c['site']['roots']['wordpress'] . '/.maintenance';
	$ours = wpshq_restore_mine( $c );
	if ( $on ) {
		if ( false === file_put_contents( $file, '<?php $upgrading = ' . ( time() - 600 + $seconds ) . '; // ' . $ours . "\n", LOCK_EX ) ) {
			throw new WPSHQ_Restore_Stop( 'not_writable' );
		}
	} elseif ( str_contains( (string) @file_get_contents( $file ), $ours ) ) {
		unlink( $file );
	}
	if ( function_exists( 'opcache_invalidate' ) ) {
		@opcache_invalidate( $file, true );
	}
}

/**
 * Whether our maintenance page still keeps visitors out.
 *
 * @param array $c Context.
 * @return bool
 */
function wpshq_restore_is_closed( $c ) {
	$text = (string) @file_get_contents( $c['site']['roots']['wordpress'] . '/.maintenance' );
	return str_contains( $text, wpshq_restore_mine( $c ) ) && preg_match( '/= (\d+);/', $text, $found ) && time() - $found[1] < 600;
}

/**
 * Renames a file, folder or link between its place in the site and the working folder. Both are on one disk.
 *
 * @param array  $target From wpshq_restore_target().
 * @param string $kept   Path in the working folder.
 * @param bool   $out    Out of the site, or into it.
 * @throws WPSHQ_Restore_Stop When it doesn't work, or the place is no longer the one that was checked.
 */
function wpshq_restore_rename( $target, $kept, $out ) {
	$done = wpshq_backup_in(
		$target['dir'],
		function () use ( $target, $kept, $out ) {
			if ( $out ) {
				return @rename( $target['name'], $kept );
			}
			// Two names of one file: the system leaves both.
			return @rename( $kept, $target['name'] ) && ( 'file' !== wpshq_restore_kind( $kept ) || @unlink( $kept ) );
		}
	);
	if ( true !== $done ) {
		throw new WPSHQ_Restore_Stop( 'cant_rename', wpshq_backup_path_out( $target['rel'] ) );
	}
}

/**
 * Makes a folder of the site that somebody removed after the plan was made.
 *
 * @param string $root Root (real path).
 * @param string $dir  Folder below it.
 */
function wpshq_restore_make_folder( $root, $dir ) {
	if ( $dir === $root || 'dir' === wpshq_restore_kind( $dir ) ) {
		return;
	}
	$up = dirname( $dir );
	wpshq_restore_make_folder( $root, $up );
	wpshq_backup_in(
		$up,
		function () use ( $dir, $up ) {
			return @mkdir( './' . substr( $dir, strlen( $up ) + 1 ), 0755 );
		}
	);
}

/**
 * Runs a statement that changes what the site or its replacement holds.
 *
 * @param mysqli $db  Connection.
 * @param string $sql Statement.
 */
function wpshq_restore_change( $db, $sql ) {
	wpshq_backup_query( $db, $sql );
}

/**
 * What is at a path, never what a link leads to.
 *
 * @param string $path Path.
 * @return string See wpshq_backup_kind().
 */
function wpshq_restore_kind( $path ) {
	clearstatcache( true );
	return wpshq_backup_kind( @lstat( $path ) );
}

/**
 * One line of the plan.
 *
 * @param array  $c    Context.
 * @param string $line JSON: k (file, dir, swap: a folder that replaces whatever is there, gone), r, p, s, m, o.
 * @return array The target and the line's own fields.
 * @throws WPSHQ_Restore_Stop When it names something no backup holds.
 */
function wpshq_restore_line( $c, $line ) {
	$plan   = json_decode( $line, true );
	$target = is_array( $plan ) && in_array( $plan['k'] ?? '', array( 'file', 'dir', 'swap', 'gone' ), true ) ? wpshq_restore_target( $c, $plan['r'] ?? null, $plan['p'] ?? null, 'dir' === $plan['k'] || 'swap' === $plan['k'] ) : null;
	// Neither a folder the restore itself stands in, nor a name no disk takes.
	foreach ( null === $target || 'dir' === $plan['k'] ? array() : array_merge( array( $c['work'] ), $c['site']['roots'] ) as $needed ) {
		$target = null !== $target && ! wpshq_backup_inside( $needed, $target['full'] ) ? $target : null;
	}
	if ( null === $target || max( array_map( 'strlen', explode( '/', $target['rel'] ) ) ) > 255 ) {
		throw new WPSHQ_Restore_Stop( 'not_allowed', is_string( $plan['p'] ?? null ) ? $plan['p'] : '' );
	}
	return $target + $plan;
}

/**
 * Looks at one line of the plan before the switch: is everything there, and can it be done?
 *
 * @param array $c     Context.
 * @param array $line  From wpshq_restore_line().
 * @param int   $n     Its number.
 * @param array $moved What earlier lines do to folders: path => dir, swap or gone.
 * @throws WPSHQ_Restore_Stop When not.
 */
function wpshq_restore_check( $c, $line, $n, $moved ) {
	$say  = wpshq_backup_path_out( $line['rel'] );
	$part = wpshq_restore_kept( $c, $n, 'part' );
	$mode = (int) ( $line['o'] ?? 0 );
	$up   = $line['dir'];
	while ( $up !== $line['root'] && ( isset( $moved[ $up ] ) || 'dir' !== wpshq_restore_kind( $up ) ) ) {
		// It comes with an earlier line. One nobody asked for would stay after an undo, and a link would lead away.
		if ( isset( $moved[ $up ] ) ? 'gone' === $moved[ $up ] && 'gone' !== $line['k'] : 'gone' !== $line['k'] || '' !== wpshq_restore_kind( $up ) ) {
			throw new WPSHQ_Restore_Stop( 'not_allowed', $say );
		}
		$up = dirname( $up );
	}
	// Only here: after the switch another folder is in that place, and an undo has to go through.
	if ( 'dir' === wpshq_restore_kind( $line['full'] ) ) {
		$is = wpshq_backup_left_out( $line['full'], true, $c['site']['places'] );
		if ( '' !== $is && 'other_site' !== $is ) {
			throw new WPSHQ_Restore_Stop( 'not_allowed', $say );
		}
		// The system moves no folder that can't be written to, whatever may be done in the one around it.
		if ( 'dir' !== $line['k'] && ! is_writable( $line['full'] . '/' ) ) {
			throw new WPSHQ_Restore_Stop( 'not_writable', $say );
		}
	}
	$disk = @stat( $up . '/' );
	$work = @stat( $c['work'] . '/' );
	if ( ! $disk || ! $work || $disk['dev'] !== $work['dev'] ) {
		throw new WPSHQ_Restore_Stop( 'other_disk', $say );
	}
	if ( ! is_writable( $up . '/' ) ) {
		throw new WPSHQ_Restore_Stop( 'not_writable', $say );
	}
	if ( 'gone' === $line['k'] ) {
		return;
	}
	if ( 'file' !== $line['k'] ) {
		if ( is_file( $part ) ) {
			unlink( $part ); // Sent for another plan.
		}
		if ( ( ! is_dir( $part ) && ! mkdir( $part ) ) || ! chmod( $part, ( $mode & 02777 ) | 0700 ) ) {
			throw new WPSHQ_Restore_Stop( 'disk_full', $say );
		}
		return;
	}
	if ( 'file' !== wpshq_restore_kind( $part ) || filesize( $part ) !== (int) $line['s'] ) {
		throw new WPSHQ_Restore_Stop( 'missing_part', $say );
	}
	// Another database in wp-config.php would leave the site without the one that was just restored.
	if ( 'wp-config.php' === $line['rel'] && ! empty( $c['site']['hand'] ) ) {
		wpshq_restore_check_config( $c, $line, $part );
	} elseif ( 'wp-config.php' === $line['rel'] ) {
		$login = wpshq_restore_config( $part );
		// phpcs:ignore Universal.Operators.StrictComparisons -- the order doesn't matter
		if ( null === $login || $login != wpshq_restore_config( $c['site']['config'] ) || $line['full'] !== $c['site']['config'] ) {
			throw new WPSHQ_Restore_Stop( 'other_config', $say );
		}
	}
	if ( ! chmod( $part, $mode & 0777 ) || ! touch( $part, (int) $line['m'] ) ) {
		throw new WPSHQ_Restore_Stop( 'not_writable', $say );
	}
}

/**
 * Whether the wp-config.php that comes in is the one that was decided on, and opens the database that was chosen: it has to
 * find this restore's own table there.
 *
 * @param array  $c    Context, with its database open.
 * @param array  $line From wpshq_restore_line().
 * @param string $part What was sent.
 * @throws WPSHQ_Restore_Stop When not.
 */
function wpshq_restore_check_config( $c, $line, $part ) {
	$site = $c['site'];
	$code = (string) file_get_contents( $part );
	$is   = $site['config_is'] ?? '';
	$no   = new WPSHQ_Restore_Stop( 'other_config', wpshq_backup_path_out( $line['rel'] ) );
	if ( $line['full'] !== $site['config'] || ! in_array( $is, array( 'backup', 'changed', 'elsewhere' ), true ) || hash( 'sha256', $code ) !== $site['config_sha'] ) {
		throw $no;
	}
	if ( 'elsewhere' === $is ) {
		return; // Nobody can tell from here, and the app was told so.
	}
	$code  = 'changed' === $is ? (string) wpshq_restore_config_with( $code, wpshq_restore_chosen( $c ) ?? array() ) : $code;
	$login = wpshq_restore_config_in( $code, true );
	$db    = $login && $login['prefix'] === $site['prefix'] && wpshq_restore_config_network( $code ) === $site['multisite'] ? wpshq_restore_connect( $login, 10 ) : 0;
	if ( is_int( $db ) ) {
		throw $no;
	}
	wpshq_restore_progress( $c );
	if ( ! isset( wpshq_restore_there( $db )[ wpshq_restore_table( $c, 'n', 0 ) ] ) ) {
		throw $no;
	}
}

/**
 * Whether the site has the right wp-config.php after the switch, by the rule of WordPress: the one in its own folder counts
 * before the one in the folder above.
 *
 * @param array $c    Context.
 * @param array $conf What the plan does to each: path => kind and line.
 * @return int The line that brings it, 0 when it stays.
 * @throws WPSHQ_Restore_Stop When another one would count, or none.
 */
function wpshq_restore_check_left( $c, $conf ) {
	$roots = $c['site']['roots'];
	$keeps = 'keep' === ( $c['site']['config_is'] ?? '' );
	foreach ( array_filter( array( $roots['wordpress'], $roots['config'] ?? '' ) ) as $dir ) {
		$full = $dir . '/wp-config.php';
		$kind = $conf[ $full ][0] ?? ( '' === wpshq_restore_kind( $full ) ? 'gone' : 'stays' );
		if ( 'gone' !== $kind ) {
			if ( $full !== $c['site']['config'] || ( $keeps ? 'stays' : 'file' ) !== $kind ) {
				throw new WPSHQ_Restore_Stop( 'other_config', 'wp-config.php' );
			}
			return $keeps ? 0 : $conf[ $full ][1];
		}
	}
	throw new WPSHQ_Restore_Stop( 'missing_part', 'wp-config.php' );
}

/**
 * Checks the whole plan and makes the journal as long as it gets. Goes on where the last request stopped.
 *
 * @param array $c Context.
 * @return bool False when the time is up.
 * @throws WPSHQ_Restore_Stop When something is missing or can't be done.
 */
function wpshq_restore_ready( $c ) {
	$db     = wpshq_restore_db( $c );
	$tables = wpshq_restore_tables( $c );
	$plan   = fopen( wpshq_restore_kept( $c, 'files', 'part' ), 'rb' );
	if ( ! $plan ) {
		throw new WPSHQ_Restore_Stop( 'missing_part', 'files' );
	}
	$loaded = $tables ? array_column( wpshq_backup_query( $db, 'SELECT t FROM ' . wpshq_restore_table( $c, 'n', 0 ) . ' WHERE state = 2' )->fetch_all(), 0 ) : array();
	foreach ( $tables as $i => $table ) {
		if ( $table['made'] ) {
			wpshq_backup_query( $db, 'CREATE TABLE IF NOT EXISTS ' . wpshq_restore_table( $c, 'n', $i ) . ' LIKE ' . wpshq_backup_name( $table['name'] ) );
		} elseif ( ! $table['gone'] && ! in_array( (string) $i, $loaded, true ) ) {
			throw new WPSHQ_Restore_Stop( 'missing_part', $table['name'] );
		}
	}
	$ties = wpshq_restore_ties( $db, array_column( $tables, 'name' ) );
	if ( $ties['tables'] || $ties['triggers'] ) {
		throw new WPSHQ_Restore_Stop( 'tied', $ties['tables'][0] ?? $ties['triggers'][0]['name'] );
	}
	$n     = 0;
	$rules = array();
	$moved = array();
	$conf  = array(); // What becomes of each wp-config.php.
	$done  = wpshq_restore_journal( $c )['at'];
	if ( 0 === $done ) {
		wpshq_restore_phase( $c, '0' );
	}
	$journal = fopen( $c['work'] . '/journal', 'ab' );
	while ( false !== ( $line = fgets( $plan ) ) ) { // phpcs:ignore Generic.CodeAnalysis.AssignmentInCondition
		$line = wpshq_restore_line( $c, $line );
		if ( ++$n > $done ) {
			if ( wpshq_restore_late( $c ) ) {
				return false;
			}
			wpshq_restore_check( $c, $line, $n, $moved );
		}
		if ( 'file' !== $line['k'] ) {
			$moved[ $line['full'] ] = $line['k'];
		}
		if ( 'wp-config.php' === $line['rel'] ) {
			$conf[ $line['full'] ] = array( $line['k'], $n );
		}
		if ( in_array( strtolower( basename( $line['full'] ) ), WPSHQ_RESTORE_RULES, true ) && in_array( $line['k'], array( 'file', 'gone' ), true ) ) {
			$rules[ $n ] = $line;
		}
		if ( $n <= $done ) {
			continue;
		}
		if ( 1 !== fwrite( $journal, '-' ) || ! fflush( $journal ) ) {
			throw new WPSHQ_Restore_Stop( 'disk_full' );
		}
	}
	wpshq_restore_make_order( $c, $plan, $rules, empty( $c['site']['hand'] ) ? 0 : wpshq_restore_check_left( $c, $conf ) );
	return true;
}

// Files that say how PHP or the web server runs what is in their folder, this file too when it is the site's own.
const WPSHQ_RESTORE_RULES = array( '.user.ini', 'php.ini', '.htaccess', 'web.config' );

/**
 * Notes the lines of the plan that go last, and first on the way back: the files above, and before them those they have PHP
 * run with every page. PHP remembers a .user.ini for minutes. So a file it names is never away for a moment, and one that
 * only the old ones name stays until "keep", as one that only the new ones name stays after an undo until "discard".
 *
 * @param array    $c     Context.
 * @param resource $plan  The plan, open.
 * @param array[]  $rules Its lines with such files, by number.
 * @param int      $conf  The line that goes first of all, or 0. A WordPress without its wp-config.php lets anybody set it up.
 * @throws WPSHQ_Restore_Stop When a file of the backup would have PHP run one that isn't there: no page would open again.
 */
function wpshq_restore_make_order( $c, $plan, $rules, $conf ) {
	$root = $c['site']['roots']['wordpress'];
	$old  = array_map( 'wpshq_restore_real_name', array_filter( array( (string) ini_get( 'auto_prepend_file' ), (string) ini_get( 'auto_append_file' ) ), fn( $file ) => str_starts_with( $file, '/' ) ) );
	$old  = array_merge( $old, wpshq_restore_named( $root ) );
	$new  = array();
	foreach ( $rules as $n => $line ) {
		$old = array_merge( $old, wpshq_restore_names( $line['full'], $line['dir'] ) );
		foreach ( 'file' === $line['k'] ? wpshq_restore_names( wpshq_restore_kept( $c, $n, 'part' ), $line['dir'] ) : array() as $name ) {
			$new[ $name ] = $line;
		}
	}
	$first = array();
	$holds = array();
	$comes = array();
	$goes  = array();
	rewind( $plan );
	$n = 0;
	while ( ( $old || $new ) && false !== ( $line = fgets( $plan ) ) ) { // phpcs:ignore Generic.CodeAnalysis.AssignmentInCondition
		++$n;
		$line = isset( $rules[ $n ] ) ? null : wpshq_restore_line( $c, $line );
		foreach ( $line ? array_merge( $old, array_keys( $new ) ) : array() as $name ) {
			if ( 'file' === $line['k'] && $name === $line['full'] ) {
				$first[ $n ]    = 'named';
				$comes[ $name ] = true;
			} elseif ( 'gone' === $line['k'] && wpshq_backup_inside( $name, $line['full'] ) ) {
				$goes[ $name ] = true;
				$first[ $n ]   = in_array( $name, $old, true ) ? 'stays' : $first[ $n ] ?? null;
			} elseif ( 'dir' === $line['k'] && wpshq_backup_inside( $name, $line['full'] ) ) {
				$holds[ $n ] = 'holds'; // Made with the others, but it can't go back before what it holds.
			}
		}
	}
	foreach ( $new as $name => $line ) {
		// Whatever the site names today works, if only because that part of the file is for another server.
		if ( ! isset( $comes[ $name ] ) && ! in_array( $name, $old, true ) && ( isset( $goes[ $name ] ) || ( '' === wpshq_restore_kind( $name ) && '' === (string) ini_get( 'open_basedir' ) ) ) ) {
			throw new WPSHQ_Restore_Stop( 'names_missing', wpshq_backup_path_out( $line['rel'] ) );
		}
	}
	// The ones this file obeys itself go at the very end, one right after the other.
	$below = array();
	$last  = array();
	foreach ( $rules as $n => $line ) {
		if ( wpshq_backup_inside( $root, $line['dir'] ) ) {
			$last[ $n ] = 'last';
		} else {
			$below[ $n ] = 'rules';
		}
	}
	$order = json_encode( array( $holds, array_filter( $first ) + $below + $last, $conf ), JSON_FORCE_OBJECT ); // phpcs:ignore WordPress.WP.AlternativeFunctions
	if ( strlen( $order ) !== file_put_contents( $c['work'] . '/order', $order ) ) {
		throw new WPSHQ_Restore_Stop( 'disk_full' );
	}
}

/**
 * What wpshq_restore_make_order() noted.
 *
 * @param array $c Context.
 * @return array{0: array<int, string>, 1: array<int, string>, 2: int} Line => what it is: folders that hold a named file, and
 *                                                             the lines that go last, in their order; and the one that goes first.
 */
function wpshq_restore_order( $c ) {
	$order = json_decode( (string) @file_get_contents( $c['work'] . '/order' ), true );
	return is_array( $order ) ? $order : array( array(), array(), 0 );
}

/**
 * A path the way roots and plans have it, also when nothing is there yet.
 *
 * @param string $path Path.
 * @return string
 */
function wpshq_restore_real_name( $path ) {
	$path = str_replace( '\\', '/', $path );
	return ( wpshq_backup_real( dirname( $path ) ) ?? dirname( $path ) ) . '/' . basename( $path );
}

/**
 * The files one .user.ini, php.ini or .htaccess has PHP run before or after every page.
 *
 * @param string $file The file.
 * @param string $dir  The folder it is for.
 * @return string[]
 */
function wpshq_restore_names( $file, $dir ) {
	$text = 'file' === wpshq_restore_kind( $file ) ? (string) @file_get_contents( $file, false, null, 0, 1048576 ) : '';
	preg_match_all( '/^[ \t]*(?:php_(?:admin_)?value[ \t]+)?auto_(?:prepend|append)_file[ \t=]+(?:"([^"\r\n]+)"|\'([^\'\r\n]+)\'|([^"\'\s;][^;\r\n]*))/mi', $text, $found, PREG_SET_ORDER );
	$out = array();
	foreach ( $found as $one ) {
		$name = trim( end( $one ) );
		if ( 'none' !== strtolower( $name ) ) {
			$out[] = wpshq_restore_real_name( preg_match( '#^(?:[a-z]:)?[/\\\\]#i', $name ) ? $name : $dir . '/' . $name );
		}
	}
	return $out;
}

/**
 * The same for all of them that count in a folder: its own and those of the folders around it.
 *
 * @param string $dir Folder.
 * @return string[]
 */
function wpshq_restore_named( $dir ) {
	$out = array();
	while ( true ) {
		foreach ( WPSHQ_RESTORE_RULES as $name ) {
			$out = array_merge( $out, wpshq_restore_names( $dir . '/' . $name, $dir ) );
		}
		if ( dirname( $dir ) === $dir ) {
			return $out;
		}
		$dir = dirname( $dir );
	}
}

/**
 * Puts the backup in place. Asked for again after a stop it goes on, also when it was on its way back.
 *
 * @param array $c Context.
 * @return array
 * @throws WPSHQ_Restore_Stop When it can't go on.
 */
function wpshq_restore_switch( $c ) {
	$phase = wpshq_restore_journal( $c )['phase'];
	if ( 'S' === $phase ) {
		return wpshq_restore_settle( $c );
	}
	if ( 'K' === $phase || 'X' === $phase ) {
		throw new WPSHQ_Restore_Stop( 'ended' );
	}
	if ( '0' === $phase ) {
		if ( wpshq_restore_someone_updates( $c ) ) {
			throw new WPSHQ_Restore_Stop( 'updating' );
		}
		if ( ! wpshq_restore_ready( $c ) ) {
			return wpshq_restore_so_far( $c );
		}
	}
	return wpshq_restore_go( $c, false );
}

/**
 * Puts everything back as it was before the switch.
 *
 * @param array $c Context.
 * @return array
 * @throws WPSHQ_Restore_Stop When it can't go on.
 */
function wpshq_restore_undo( $c ) {
	$phase = wpshq_restore_journal( $c )['phase'];
	if ( '0' === $phase ) {
		return array( 'done' => true );
	}
	if ( 'U' === $phase ) {
		return wpshq_restore_settle( $c );
	}
	if ( 'K' === $phase || 'X' === $phase ) {
		throw new WPSHQ_Restore_Stop( 'ended' );
	}
	if ( 'S' === $phase && wpshq_restore_someone_updates( $c ) ) {
		throw new WPSHQ_Restore_Stop( 'updating' );
	}
	return wpshq_restore_go( $c, true );
}

/**
 * The switch, in either direction: tables, then files; backwards files, then tables. With an object cache the site
 * opens in the next request, wpshq_restore_settle(): this one still remembers the files that were there before.
 *
 * @param array $c    Context.
 * @param bool  $back Backwards.
 * @return array
 */
function wpshq_restore_go( $c, $back ) {
	wpshq_restore_db( $c ); // Not a page of maintenance before it is known that the database answers.
	$tables = wpshq_restore_tables( $c );
	$way    = $back ? 'R' : 'F';
	if ( wpshq_restore_journal( $c )['phase'] !== $way ) {
		foreach ( array( 'good', 'cache' ) as $said ) {
			if ( is_file( $c['work'] . '/' . $said ) ) {
				unlink( $c['work'] . '/' . $said ); // Said of another switch.
			}
		}
	}
	if ( wpshq_restore_journal( $c )['phase'] !== $way || ! wpshq_restore_is_closed( $c ) ) { // Also one that is taken up when WordPress has opened the site again.
		wpshq_restore_keep_note( $c, 'wait', (string) ( time() + 10 ) );
	}
	wpshq_restore_phase( $c, $way );
	wpshq_restore_maintenance( $c, true );
	if ( ! wpshq_restore_is_quiet( $c ) ) {
		return wpshq_restore_so_far( $c );
	}
	if ( ! $back ) {
		wpshq_restore_rename_tables( $c, $tables, false );
	}
	if ( ! wpshq_restore_files( $c, $back ) ) {
		return wpshq_restore_so_far( $c );
	}
	if ( $back ) {
		wpshq_restore_rename_tables( $c, $tables, true );
	}
	if ( $tables ) {
		wpshq_restore_page_cache( $c );
	}
	wpshq_restore_tell_connector( $c, $back );
	if ( function_exists( 'opcache_reset' ) ) {
		@opcache_reset(); // The next request is the first that may run a file of the site.
	}
	// The rules that came in may keep the next request from getting here. Then WordPress opens the site by itself.
	wpshq_restore_maintenance( $c, true, 60 );
	wpshq_restore_phase( $c, $back ? 'U' : 'S' );
	return wpshq_restore_has_cache( $c ) ? wpshq_restore_so_far( $c ) : wpshq_restore_settle( $c );
}

/**
 * Keeps a few words in the working folder.
 *
 * @param array  $c    Context.
 * @param string $name File.
 * @param string $text Words.
 * @return bool
 */
function wpshq_restore_keep_note( $c, $name, $text ) {
	return strlen( $text ) === @file_put_contents( $c['work'] . '/' . $name, $text );
}

/**
 * Waits for requests that began before the maintenance page: at their end they may write what they read at their beginning,
 * by then into the other database. Each has a connection to the database, and none begins while the site is closed. Ten
 * seconds at most: other programs, or another site, can use the same database, and some connections never end.
 *
 * @param array $c Context.
 * @return bool False when the time of this request is up.
 */
function wpshq_restore_is_quiet( $c ) {
	$note  = $c['work'] . '/wait';
	$until = (int) @file_get_contents( $note ); // None: it was waited already.
	if ( $until > time() + 10 ) { // The clock was put back.
		$until = time() + 10;
		wpshq_restore_keep_note( $c, 'wait', (string) $until );
	}
	$free = 0;
	while ( time() < $until && $free < 2 ) { // Twice, because one may be about to open its connection.
		if ( wpshq_restore_late( $c ) ) {
			return false;
		}
		$free = 0 === wpshq_restore_visitors( $c['db'] ) ? $free + 1 : 0;
		usleep( 100000 );
	}
	if ( is_file( $note ) ) {
		unlink( $note );
	}
	return true;
}

/**
 * How many others have the site's database open.
 *
 * @param mysqli $db Connection.
 * @return int|null Null when the server doesn't say.
 */
function wpshq_restore_visitors( $db ) {
	try {
		$name = (string) wpshq_backup_query( $db, 'SELECT DATABASE()' )->fetch_row()[0];
		$all  = wpshq_backup_query( $db, 'SHOW PROCESSLIST' )->fetch_all();
	} catch ( RuntimeException $e ) {
		return null;
	}
	return count( array_filter( $all, fn( $row ) => (int) $row[0] !== $db->thread_id && 0 === strcasecmp( (string) $row[3], $name ) ) );
}

/**
 * Puts the folder with kept pages away: they show the other database. An empty one takes its place, and it goes with the
 * working folder. What can't be done isn't: a kept page is no reason to stop a switch.
 *
 * @param array $c Context.
 */
function wpshq_restore_page_cache( $c ) {
	$dir  = array_search( 'cache', $c['site']['places']['left_out'], true );
	$new  = $c['work'] . '/pages.new'; // While it is there this isn't done.
	$stat = is_string( $dir ) ? @lstat( $dir ) : false;
	if ( '' === wpshq_restore_kind( $new ) ) {
		$work = @lstat( $c['work'] );
		if ( ! $stat || ! $work || 'dir' !== wpshq_backup_kind( $stat ) || $stat['dev'] !== $work['dev'] || ! @mkdir( $new ) ) {
			return;
		}
	}
	if ( $stat ) {
		@chmod( $new, $stat['mode'] & 07777 );
		$i = 1;
		while ( '' !== wpshq_restore_kind( $c['work'] . '/pages' . $i ) ) {
			++$i;
		}
		if ( ! @rename( $dir, $c['work'] . '/pages' . $i ) ) {
			@rmdir( $new );
			return;
		}
	}
	@rename( $new, $dir );
	$i = 1;
	while ( @chmod( $c['work'] . '/pages' . $i, 0 ) ) { // Some keep pages as PHP files, and no server is to run one of them here.
		++$i;
	}
}

/**
 * Leaves a note for the connector, which clears the caches again: a request that outlasted the wait may have filled them.
 *
 * @param array $c    Context.
 * @param bool  $back Backwards.
 */
function wpshq_restore_tell_connector( $c, $back ) {
	$file = $c['site']['places']['content'] . '/wpshq-restore-done.php';
	if ( $back && ! empty( $c['site']['hand'] ) && ! is_file( $c['site']['roots']['wordpress'] . '/wp-load.php' ) ) {
		@unlink( $file ); // There is no WordPress again that would find it.
	} elseif ( @file_put_contents( $file, "<?php\n// The site was switched to another database: the caches are cleared at the next request.\n" ) ) {
		@touch( $file, time() );
	}
}

/**
 * An answer in the middle of the switch.
 *
 * @param array $c Context.
 * @return array
 */
function wpshq_restore_so_far( $c ) {
	$text = substr( (string) file_get_contents( $c['work'] . '/journal' ), WPSHQ_RESTORE_HEAD );
	return array(
		'done'  => false,
		'phase' => wpshq_restore_journal( $c )['phase'],
		'at'    => substr_count( $text, 'd' ),
		'of'    => strlen( $text ),
	);
}

/**
 * Whether tables of the database exist.
 *
 * @param mysqli $db Connection.
 * @return array<string, true> By quoted name.
 */
function wpshq_restore_there( $db ) {
	$there = array();
	foreach ( wpshq_backup_query( $db, 'SHOW TABLES' )->fetch_all() as $row ) {
		$there[ wpshq_backup_name( $row[0] ) ] = true;
	}
	return $there;
}

/**
 * Switches all tables in one statement. Servers document that as one step, but old ones could be cut off in it: so only
 * what is still to do is asked for, by looking at which tables exist.
 *
 * @param array   $c      Context.
 * @param array[] $tables From wpshq_restore_tables().
 * @param bool    $back   Backwards.
 */
function wpshq_restore_rename_tables( $c, $tables, $back ) {
	if ( ! $tables ) {
		return;
	}
	$db    = $c['db'];
	$there = wpshq_restore_there( $db );
	$steps = array();
	$fresh = true; // Not one of them is moved yet.
	foreach ( $tables as $i => $table ) {
		$name = wpshq_backup_name( $table['name'] );
		$new  = wpshq_restore_table( $c, 'n', $i );
		$old  = wpshq_restore_table( $c, 'o', $i );
		if ( $back ) {
			$fresh = $fresh && ! isset( $there[ $new ] ) && ( ! $table['gone'] || isset( $there[ $old ] ) );
			if ( ! $table['gone'] && ! isset( $there[ $new ] ) && isset( $there[ $name ] ) ) {
				$steps[] = "$name TO $new";
				unset( $there[ $name ] );
			}
			if ( isset( $there[ $old ] ) ) {
				if ( isset( $there[ $name ] ) ) {
					$steps[] = "$name TO " . wpshq_restore_aside( $c, $there ); // Somebody made it again meanwhile.
				}
				$steps[] = "$old TO $name";
			}
		} else {
			$fresh = $fresh && ! isset( $there[ $old ] ) && ( $table['gone'] || isset( $there[ $new ] ) );
			if ( isset( $there[ $name ] ) && ( $table['gone'] || isset( $there[ $new ] ) ) ) {
				$steps[] = "$name TO " . ( isset( $there[ $old ] ) ? wpshq_restore_aside( $c, $there ) : $old );
			}
			if ( isset( $there[ $new ] ) ) {
				$steps[] = "$new TO $name";
			}
		}
	}
	if ( $fresh && ! empty( $c['site']['hand'] ) ) {
		wpshq_restore_carry_nothing( $c, $tables, $back );
	} elseif ( $fresh ) {
		wpshq_restore_carry( $c, $tables, $back );
	}
	if ( $steps ) {
		// With the checks on, foreign keys go along with the tables they point to.
		wpshq_backup_query( $db, 'SET SESSION foreign_key_checks = 1' );
		wpshq_restore_change( $db, 'RENAME TABLE ' . implode( ', ', $steps ) );
		wpshq_backup_query( $db, 'SET SESSION foreign_key_checks = 0' );
	}
}

/**
 * A free name for a table that came up where another one belongs.
 *
 * @param array $c     Context.
 * @param array $there From wpshq_restore_there(); the name is added.
 * @return string
 */
function wpshq_restore_aside( $c, &$there ) {
	$i = 1000000;
	while ( isset( $there[ wpshq_restore_table( $c, 'o', $i ) ] ) ) {
		++$i;
	}
	$there[ wpshq_restore_table( $c, 'o', $i ) ] = true;
	return wpshq_restore_table( $c, 'o', $i );
}

/**
 * Switches the files, line by line.
 *
 * @param array $c    Context.
 * @param bool  $back Backwards, from the last line.
 * @return bool False when the time is up.
 */
function wpshq_restore_files( $c, $back ) {
	$marks = substr( (string) file_get_contents( $c['work'] . '/journal' ), WPSHQ_RESTORE_HEAD );
	$plan  = fopen( wpshq_restore_kept( $c, 'files', 'part' ), 'rb' );
	$lines = array(); // Where each line begins.
	$at    = 0;
	while ( false !== ( $line = fgets( $plan ) ) ) { // phpcs:ignore Generic.CodeAnalysis.AssignmentInCondition
		$lines[] = $at;
		$at     += strlen( $line );
	}
	if ( ! $back && ! wpshq_restore_sweep( $c, false ) ) {
		return false;
	}
	list( $holds, $last, $conf ) = wpshq_restore_order( $c );
	$turn                        = array();
	foreach ( array_keys( $lines ) as $n ) {
		if ( ! isset( $last[ $n + 1 ] ) ) {
			$turn[] = $n + 1;
		}
	}
	$turn = array_merge( $turn, array_keys( $last ) );
	if ( $conf ) {
		$turn = array_merge( array( $conf ), array_diff( $turn, array( $conf ) ) );
	}
	foreach ( $back ? array_reverse( $turn ) : $turn as $n ) {
		$mark = $marks[ $n - 1 ] ?? '-';
		if ( $back ? '-' === $mark || 'u' === $mark : 'd' === $mark ) {
			continue;
		}
		$how = $n === $conf && 'changed' === $c['site']['config_is'] ? 'config' : $last[ $n ] ?? $holds[ $n ] ?? '';
		// Once one of the last ones has changed the next request may not get here any more.
		if ( 'last' !== $how && wpshq_restore_late( $c ) ) {
			return false;
		}
		fseek( $plan, $lines[ $n - 1 ] );
		$line = wpshq_restore_line( $c, (string) fgets( $plan ) );
		wpshq_restore_mark( $c, $n, $back ? 'r' : 'b' );
		if ( 'stays' !== $how && ! ( $back ? wpshq_restore_file_back( $c, $line, $n, $how ) : wpshq_restore_file( $c, $line, $n, $how ) ) ) {
			return false;
		}
		wpshq_restore_mark( $c, $n, $back ? 'u' : 'd' );
	}
	return ! $back || wpshq_restore_sweep( $c, true );
}

/**
 * Folders that were made only for this restore ("open") hold nothing but what came with it or since. So an undo takes that
 * along, as it does with folders the backup brought, and another switch puts it back.
 *
 * @param array $c    Context.
 * @param bool  $back Out of them, or into them.
 * @return bool False when the time is up.
 */
function wpshq_restore_sweep( $c, $back ) {
	$made = $c['site']['made'] ?? array();
	foreach ( $made as $i => $dir ) {
		$kept = wpshq_restore_kept( $c, 'made' . $i, 'part' );
		if ( 'dir' !== wpshq_restore_kind( $dir ) || ( 'dir' !== wpshq_restore_kind( $kept ) && ! ( $back && mkdir( $kept, 0700 ) ) ) ) {
			continue;
		}
		if ( ! $back && ! wpshq_restore_names_of( $c, $kept, false ) ) {
			return false;
		}
		foreach ( array_diff( (array) @scandir( $back ? $dir : $kept ), array( '.', '..' ) ) as $name ) {
			$full = $dir . '/' . $name;
			if ( str_starts_with( $name, 'wpshq-restore-' ) || in_array( $full, $made, true ) || '' !== wpshq_restore_kind( $back ? $kept . '/' . $name : $full ) ) {
				continue;
			}
			wpshq_restore_rename(
				array(
					'dir'  => $dir,
					'name' => './' . $name,
					'rel'  => $name,
				),
				$kept . '/' . $name,
				$back
			);
			if ( wpshq_restore_late( $c ) ) {
				return false;
			}
		}
		if ( $back && ! wpshq_restore_names_of( $c, $kept, true ) ) {
			return false;
		}
	}
	return true;
}

/**
 * Writes the backup's wp-config.php with the login that was chosen. The one that was typed in is written nowhere but into
 * this file: what waits in the working folder is the backup's own.
 *
 * @param array $c    Context.
 * @param array $line From wpshq_restore_line().
 * @param int   $n    Its number.
 * @return bool
 * @throws WPSHQ_Restore_Stop When it can't be done.
 */
function wpshq_restore_config_in_place( $c, $line, $n ) {
	$code = wpshq_restore_config_with( (string) @file_get_contents( wpshq_restore_kept( $c, $n, 'part' ) ), wpshq_restore_chosen( $c ) ?? array() );
	$old  = wpshq_restore_kept( $c, $n, 'old' );
	$mark = wpshq_restore_kept( $c, $n, 'made' ); // From here on what is in its place is ours.
	if ( null === $code ) {
		throw new WPSHQ_Restore_Stop( 'config_unreadable', $line['p'] );
	}
	if ( '' === wpshq_restore_kind( $mark ) ) {
		// With an old one kept already, an undo was cut off right before it came back.
		if ( '' !== wpshq_restore_kind( $line['full'] ) && '' === wpshq_restore_kind( $old ) ) {
			wpshq_restore_rename( $line, $old, true );
		}
		wpshq_restore_touch( $mark );
	}
	$error = wpshq_backup_in(
		$line['dir'],
		function () use ( $line, $code ) {
			if ( '' !== wpshq_restore_kind( $line['full'] ) && ! wpshq_restore_delete( $line['name'], false ) ) {
				return 'cant_rename';
			}
			$mask = umask( 0077 );
			$made = wpshq_restore_write( $line['name'], $line['full'], 0, strlen( $code ), $code );
			umask( $mask );
			return '' === $made && ! chmod( $line['name'], (int) ( $line['o'] ?? 0600 ) & 0777 ) ? 'not_writable' : $made;
		}
	);
	if ( '' !== $error ) {
		throw new WPSHQ_Restore_Stop( $error ?? 'cant_rename', $line['p'] );
	}
	return true;
}

/**
 * The same backwards: what was written is deleted, not kept, and the old one returns.
 *
 * @param array $c    Context.
 * @param array $line From wpshq_restore_line().
 * @param int   $n    Its number.
 * @return bool
 * @throws WPSHQ_Restore_Stop When it can't be done.
 */
function wpshq_restore_config_back( $c, $line, $n ) {
	$old  = wpshq_restore_kept( $c, $n, 'old' );
	$mark = wpshq_restore_kept( $c, $n, 'made' );
	$had  = '' !== wpshq_restore_kind( $old );
	// With an old one the note goes first: without it, what is there next would be taken for ours. Without one it goes last.
	if ( $had && '' !== wpshq_restore_kind( $mark ) ) {
		wpshq_restore_delete( $mark, false );
	}
	if ( $had ) {
		wpshq_restore_rename( $line, $old, false );
	} elseif ( '' !== wpshq_restore_kind( $mark ) ) {
		$gone = wpshq_backup_in( $line['dir'], fn() => '' === wpshq_restore_kind( $line['full'] ) || wpshq_restore_delete( $line['name'], false ) );
		if ( true !== $gone ) {
			throw new WPSHQ_Restore_Stop( 'cant_rename', $line['p'] );
		}
		wpshq_restore_delete( $mark, false );
	}
	return true;
}

/**
 * Makes an empty file that says something by being there.
 *
 * @param string $file Path in the working folder.
 * @throws WPSHQ_Restore_Stop When it can't be made.
 */
function wpshq_restore_touch( $file ) {
	if ( ! touch( $file ) ) {
		throw new WPSHQ_Restore_Stop( 'not_writable' );
	}
}

/**
 * Puts one file or folder in its place: what is there goes to .old, .part comes in. Each is there or not, so a second try
 * finds what the first one left to do.
 *
 * @param array  $c    Context.
 * @param array  $line From wpshq_restore_line().
 * @param int    $n    Its number.
 * @param string $how  From wpshq_restore_order(); '' for most.
 * @return bool False when the time is up.
 * @throws WPSHQ_Restore_Stop When it can't be done.
 */
function wpshq_restore_file( $c, $line, $n, $how ) {
	if ( 'config' === $how ) {
		return wpshq_restore_config_in_place( $c, $line, $n );
	}
	$part = wpshq_restore_kept( $c, $n, 'part' );
	$old  = wpshq_restore_kept( $c, $n, 'old' );
	$gone = 'gone' === $line['k'];
	if ( ! $gone && '' === wpshq_restore_kind( $part ) ) {
		if ( '' !== wpshq_restore_kind( wpshq_restore_kept( $c, $n, 'lost' ) ) ) {
			throw new WPSHQ_Restore_Stop( 'missing_part', wpshq_backup_path_out( $line['rel'] ) );
		}
		return wpshq_restore_hide( $c, $n ); // It is in its place.
	}
	$there = wpshq_restore_kind( $line['full'] );
	$had   = '' !== wpshq_restore_kind( $old );
	if ( 'dir' === $line['k'] && 'dir' === $there ) {
		return ! in_array( $line['full'], $c['site']['made'] ?? array(), true ) || chmod( $line['full'], ( (int) ( $line['o'] ?? 0755 ) & 02777 ) | 0700 );
	}
	if ( $gone && $had ) {
		return wpshq_restore_hide( $c, $n );
	}
	if ( ! $gone && ! wpshq_restore_names_of( $c, $part, false ) ) {
		return false;
	}
	if ( '' !== $how && 'file' === $line['k'] && 'file' === $there ) {
		if ( ! $had ) {
			wpshq_restore_second_name( $line, $old );
		}
	} elseif ( '' !== $there ) {
		wpshq_restore_rename( $line, $had ? wpshq_restore_free( $c, $n ) : $old, true );
	}
	if ( ! $gone ) {
		wpshq_restore_make_folder( $line['root'], $line['dir'] );
		wpshq_restore_rename( $line, $part, false );
	}
	return wpshq_restore_hide( $c, $n );
}

/**
 * The same backwards: what came in goes back to .part, .old returns.
 *
 * @param array  $c    Context.
 * @param array  $line From wpshq_restore_line().
 * @param int    $n    Its number.
 * @param string $how  As above.
 * @return bool False when the time is up.
 */
function wpshq_restore_file_back( $c, $line, $n, $how ) {
	if ( 'config' === $how ) {
		return wpshq_restore_config_back( $c, $line, $n );
	}
	$part  = wpshq_restore_kept( $c, $n, 'part' );
	$old   = wpshq_restore_kept( $c, $n, 'old' );
	$lost  = wpshq_restore_kept( $c, $n, 'lost' );
	$there = wpshq_restore_kind( $line['full'] );
	$had   = wpshq_restore_kind( $old );
	$over  = '' !== $how && 'file' === $line['k'] && 'file' === $there && 'file' === $had;
	if ( '' === $had && '' !== $there && ( 'named' === $how || 'holds' === $how ) ) {
		return true; // It is new, and PHP may go on asking for it: "discard" takes it.
	}
	if ( 'gone' !== $line['k'] && '' === wpshq_restore_kind( $part ) && '' === wpshq_restore_kind( $lost ) ) {
		if ( '' === $there ) {
			touch( $lost ); // Somebody deleted it. Without this the old file would be taken for it next time.
		} elseif ( $over ) {
			wpshq_restore_second_name( $line, $part );
		} else {
			wpshq_restore_rename( $line, $part, true );
			$there = '';
		}
	}
	if ( '' !== $had ) {
		if ( ! wpshq_restore_names_of( $c, $old, false ) ) {
			return false;
		}
		if ( '' !== $there && ! $over ) {
			wpshq_restore_rename( $line, wpshq_restore_free( $c, $n ), true );
		}
		wpshq_restore_make_folder( $line['root'], $line['dir'] );
		wpshq_restore_rename( $line, $old, false );
	}
	return wpshq_restore_hide( $c, $n );
}

/**
 * Keeps a file of the site in the working folder as well, so that another one can take its name without a moment between.
 *
 * @param array  $target From wpshq_restore_target().
 * @param string $kept   Path in the working folder.
 * @throws WPSHQ_Restore_Stop When it can't be kept.
 */
function wpshq_restore_second_name( $target, $kept ) {
	$done = wpshq_backup_in(
		$target['dir'],
		function () use ( $target, $kept ) {
			if ( function_exists( 'link' ) && @link( $target['name'], $kept ) ) {
				return true;
			}
			// Not every disk can do that. A copy that is cut off must not be taken for the file.
			$stat = @lstat( $target['name'] );
			return $stat && @copy( $target['name'], $kept . '.new' ) && @chmod( $kept . '.new', $stat['mode'] & 07777 ) && @touch( $kept . '.new', $stat['mtime'] ) && @rename( $kept . '.new', $kept );
		}
	);
	if ( true !== $done ) {
		throw new WPSHQ_Restore_Stop( 'cant_rename', wpshq_backup_path_out( $target['rel'] ) );
	}
}

// Stands for the dots in the names of files that wait inside a folder. Windows takes no control characters.
const WPSHQ_RESTORE_DOT = '\\' === DIRECTORY_SEPARATOR ? "\u{F02E}" : "\x01\x02";

/**
 * Takes the dots out of the names of all files in a folder that waits, or puts them back: without its ending no server runs
 * a file, whoever learns where it is. A name that has none any more is done, so this can be cut off and asked for again.
 *
 * @param array  $c    Context.
 * @param string $dir  Folder; anything else is left alone.
 * @param bool   $hide Out, or back.
 * @return bool False when the time is up.
 */
function wpshq_restore_names_of( $c, $dir, $hide ) {
	if ( 'dir' !== wpshq_restore_kind( $dir ) ) {
		return true;
	}
	$names = wpshq_backup_in(
		$dir,
		function () {
			return @scandir( '.' );
		}
	);
	foreach ( array_diff( is_array( $names ) ? $names : array(), array( '.', '..' ) ) as $name ) {
		if ( 'dir' === wpshq_backup_kind( @lstat( $dir . '/' . $name ) ) ) {
			if ( ! wpshq_restore_names_of( $c, $dir . '/' . $name, $hide ) ) {
				return false;
			}
			continue;
		}
		$to = $hide ? str_replace( '.', WPSHQ_RESTORE_DOT, $name ) : str_replace( WPSHQ_RESTORE_DOT, '.', $name );
		if ( $to !== $name ) {
			// shortcut: a name that gets too long, or in a folder that lets nobody write, stays; if that matters, take the folder's rights away.
			wpshq_backup_in(
				$dir,
				function () use ( $name, $to ) {
					return @rename( './' . $name, './' . $to );
				}
			);
			if ( wpshq_restore_late( $c ) ) {
				return false;
			}
		}
	}
	return true;
}

/**
 * Hides what waits for a line of the plan, see wpshq_restore_names_of().
 *
 * @param array $c Context.
 * @param int   $n Line.
 * @return bool False when the time is up.
 */
function wpshq_restore_hide( $c, $n ) {
	$done = wpshq_restore_names_of( $c, wpshq_restore_kept( $c, $n, 'part' ), true ) && wpshq_restore_names_of( $c, wpshq_restore_kept( $c, $n, 'old' ), true );
	$i    = 1;
	while ( $done && '' !== wpshq_restore_kind( wpshq_restore_kept( $c, $n, 'aside' . $i ) ) ) {
		$done = wpshq_restore_names_of( $c, wpshq_restore_kept( $c, $n, 'aside' . $i ), true );
		++$i;
	}
	return $done;
}

/**
 * A free place for something that came up during the switch where a file of the restore belongs.
 *
 * @param array $c Context.
 * @param int   $n Line.
 * @return string
 */
function wpshq_restore_free( $c, $n ) {
	$i = 1;
	while ( '' !== wpshq_restore_kind( wpshq_restore_kept( $c, $n, 'aside' . $i ) ) ) {
		++$i;
	}
	return wpshq_restore_kept( $c, $n, 'aside' . $i );
}

/**
 * Clears the object cache and opens the site again. The cache gets one try: if it ended a request, the site opens without.
 *
 * @param array $c Context.
 * @return array done, and cache: cleared, nothing (to clear) or failed.
 * @throws WPSHQ_Restore_Stop When a switch is under way.
 */
function wpshq_restore_settle( $c ) {
	if ( ! in_array( wpshq_restore_journal( $c )['phase'], array( 'S', 'U' ), true ) ) {
		throw new WPSHQ_Restore_Stop( 'not_switched' );
	}
	$said = (string) @file_get_contents( $c['work'] . '/cache' );
	if ( '' === $said ) {
		$said = wpshq_restore_has_cache( $c ) ? 'begun ' . bin2hex( random_bytes( 8 ) ) : 'nothing';
		if ( 'nothing' !== $said && wpshq_restore_keep_note( $c, 'cache', $said ) ) {
			if ( ! wpshq_restore_someone_updates( $c ) ) {
				wpshq_restore_maintenance( $c, true, 60 );
			}
			return array( 'then' => wpshq_restore_clears( $c, $said ) );
		}
	}
	return wpshq_restore_opens( $c, str_starts_with( $said, 'begun' ) ? 'failed' : $said );
}

/**
 * Takes the maintenance page away.
 *
 * @param array  $c    Context.
 * @param string $said What became of the object cache.
 * @return array
 */
function wpshq_restore_opens( $c, $said ) {
	wpshq_restore_keep_note( $c, 'cache', $said );
	wpshq_restore_maintenance( $c, false );
	return array(
		'done'  => true,
		'cache' => $said,
	);
}

/**
 * "clear": the object cache once more, while the site is open. For a site whose plugin doesn't do it.
 *
 * @param array $c Context.
 * @return array As from wpshq_restore_settle().
 * @throws WPSHQ_Restore_Stop When the site is not switched, or half.
 */
function wpshq_restore_clear( $c ) {
	if ( ! in_array( wpshq_restore_journal( $c )['phase'], array( 'S', 'U' ), true ) ) {
		throw new WPSHQ_Restore_Stop( 'not_switched' );
	}
	return wpshq_restore_has_cache( $c ) ? array( 'then' => wpshq_restore_clears( $c, '' ) ) : array(
		'done'  => true,
		'cache' => 'nothing',
	);
}

/**
 * Whether there is a WordPress that keeps an object cache between requests.
 *
 * @param array $c Context.
 * @return bool
 */
function wpshq_restore_has_cache( $c ) {
	$root   = $c['site']['roots']['wordpress'];
	$around = dirname( $root );
	clearstatcache( true );
	// Where wp-load.php looks. Without one it would begin to set up a new site.
	return ( is_file( $root . '/wp-config.php' ) || ( is_file( $around . '/wp-config.php' ) && ! is_file( $around . '/wp-settings.php' ) ) )
		&& is_file( $root . '/wp-load.php' ) && is_file( $c['site']['places']['content'] . '/object-cache.php' );
}

/**
 * Makes this request ready to load WordPress up to its object cache: no page of maintenance, no page cache, no plugin.
 *
 * @param array  $c     Context.
 * @param string $begun What was noted about it; '' for "clear".
 * @return Closure For when it is loaded, which only the end of this file can do.
 */
function wpshq_restore_clears( $c, $begun ) {
	$no = array(
		'accepted_args' => 0,
		'function'      => fn() => false,
	);
	foreach ( array( 'enable_maintenance_mode', 'enable_loading_advanced_cache_dropin' ) as $name ) {
		$GLOBALS['wp_filter'][ $name ][0]['wpshq_restore'] = $no; // phpcs:ignore WordPress.WP.GlobalVariablesOverride -- WordPress takes over what is there before it
	}
	// W3 Total Cache finds its own files only once its page cache is loaded. Without them its object cache keeps nothing.
	$GLOBALS['wp_filter']['enable_loading_object_cache_dropin'][0]['wpshq_restore'] = array( // phpcs:ignore WordPress.WP.GlobalVariablesOverride -- as above
		'accepted_args' => 0,
		'function'      => function () {
			$w3tc = ( defined( 'WP_PLUGIN_DIR' ) ? WP_PLUGIN_DIR : WP_CONTENT_DIR . '/plugins' ) . '/w3-total-cache/w3-total-cache-api.php';
			if ( is_file( $w3tc ) && str_contains( (string) @file_get_contents( WP_CONTENT_DIR . '/object-cache.php' ), 'W3TC_DIR' ) ) {
				require_once $w3tc;
			}
			return true;
		},
	);
	define( 'SHORTINIT', true ); // phpcs:ignore WordPress.NamingConventions.PrefixAllGlobals -- WordPress' own
	// A network looks up its site by the address.
	$url  = parse_url( $c['site']['url'] ); // phpcs:ignore WordPress.WP.AlternativeFunctions.parse_url_parse_url -- no WordPress
	$path = rtrim( $url['path'] ?? '', '/' ) . '/';
	unset( $_SERVER['HTTP_X_WPSHQ_RESTORE'], $_ENV['HTTP_X_WPSHQ_RESTORE'] );
	$_SERVER['HTTP_HOST']   = ( $url['host'] ?? '' ) . ( isset( $url['port'] ) ? ':' . $url['port'] : '' );
	$_SERVER['REQUEST_URI'] = $path;
	$_SERVER['SCRIPT_NAME'] = $path . 'index.php';
	$_SERVER['PHP_SELF']    = $path . 'index.php';
	ini_set( 'default_socket_timeout', '5' ); // phpcs:ignore WordPress.PHP.IniSet, Squiz.PHP.DiscouragedFunctions -- a cache that doesn't answer
	if ( function_exists( 'set_time_limit' ) ) {
		@set_time_limit( 30 ); // phpcs:ignore Squiz.PHP.DiscouragedFunctions -- the site may have none
	}
	ob_start( fn() => '' );
	// The lock ends with this step: a cache that hangs must not keep the site closed.
	return fn() => wpshq_restore_cleared( $c, $begun );
}

/**
 * Clears the cache of the WordPress that is loaded now, and answers.
 *
 * @param array  $c     Context.
 * @param string $begun As above.
 */
function wpshq_restore_cleared( $c, $begun ) {
	$said = wpshq_restore_flush();
	// Whatever the site's files changed about this request.
	for ( $i = ob_get_level(); $i > 0; --$i ) {
		@ob_end_clean();
	}
	set_error_handler( null ); // phpcs:ignore WordPress.PHP.DevelopmentFunctions -- takes one away
	set_exception_handler( null );
	error_reporting( 0 ); // phpcs:ignore WordPress.PHP.DiscouragedPHPFunctions, WordPress.PHP.DevelopmentFunctions, PluginCheck.CodeAnalysis.PHPErrorReporting -- as in wpshq_restore_door()
	ini_set( 'display_errors', '0' ); // phpcs:ignore WordPress.PHP.IniSet, Squiz.PHP.DiscouragedFunctions, PluginCheck.CodeAnalysis.PHPErrorReporting -- as above
	chdir( __DIR__ );
	header_remove();
	http_response_code( 200 );
	wpshq_restore_headers();
	$out = array(
		'done'  => true,
		'cache' => $said,
	);
	if ( '' !== $begun ) {
		$lock = wpshq_restore_lock( $c['work'] );
		// Somebody may have gone on without this request. Then the site isn't its to open.
		$ours = ! is_string( $lock ) && (string) @file_get_contents( $c['work'] . '/cache' ) === $begun;
		$out  = $ours ? wpshq_restore_opens( $c, $said ) : array( 'done' => false );
	}
	wpshq_restore_say( $out );
	for ( $i = ob_get_level(); $i > 0; --$i ) {
		@ob_end_flush();
	}
	ob_start( fn() => '' ); // What the site says as the request ends.
}

/**
 * Clears the object cache of the WordPress that is loaded, and looks whether that is true.
 *
 * @return string cleared, nothing or failed.
 */
function wpshq_restore_flush() {
	global $wpdb, $wp_object_cache;
	if ( ! function_exists( 'wp_using_ext_object_cache' ) || ! wp_using_ext_object_cache() ) {
		return 'nothing'; // The drop-in is there but switched off.
	}
	try {
		if ( is_object( $wp_object_cache ) && 'class-wp-object-cache.php' === basename( (string) ( new ReflectionClass( $wp_object_cache ) )->getFileName() ) ) {
			return 'failed'; // WordPress' own, which keeps nothing: the drop-in gave up in this request. What it kept before is still there.
		}
		$key = 'wpshq_restore_' . bin2hex( random_bytes( 8 ) );
		wp_cache_set( $key, 1, 'options', 60 );
		if ( false === wp_cache_flush() ) {
			return 'failed';
		}
		$again = 'W3TC\ObjectCache_WpObjectCache_Regular';
		if ( is_a( $wp_object_cache, 'W3TC\ObjectCache_WpObjectCache' ) && class_exists( $again ) ) {
			$wp_object_cache = new $again(); // phpcs:ignore WordPress.WP.GlobalVariablesOverride -- the one that cleared it still reads by the old count
		}
		if ( false !== wp_cache_get( $key, 'options', true ) ) { // true: not from this request's memory.
			return 'failed';
		}
		$all = wp_cache_get( 'alloptions', 'options', true );
		if ( ! is_array( $all ) ) {
			return 'cleared';
		}
		// Some read them in again at once. Then they have to be this database's.
		$marks = implode( ', ', array_fill( 0, max( 1, count( $all ) ), '%s' ) );
		$rows  = array_column( (array) $wpdb->get_results( $wpdb->prepare( "SELECT option_name, option_value FROM $wpdb->options WHERE option_name IN ($marks)", $all ? array_keys( $all ) : array( '' ) ), ARRAY_N ), 1, 0 ); // phpcs:ignore WordPress.DB -- WordPress' own name, and the cache is what is in doubt
		return array_diff_assoc( $all, $rows ) ? 'failed' : 'cleared';
	} catch ( Throwable $e ) {
		return 'failed';
	}
}

/**
 * What takes the place of what: the tables in use, and those that will be after the switch, or after the undo.
 *
 * @param array   $c      Context.
 * @param array[] $tables From wpshq_restore_tables().
 * @param bool    $back   To the old tables.
 * @return array{0: array<string, string>, 1: array<string, string>} Name => quoted name; without those that don't exist.
 */
function wpshq_restore_before_after( $c, $tables, $back ) {
	$there = wpshq_restore_there( $c['db'] );
	$live  = array();
	foreach ( array_keys( $there ) as $quoted ) {
		$live[ str_replace( '``', '`', substr( $quoted, 1, -1 ) ) ] = $quoted;
	}
	$next = $live;
	foreach ( $tables as $i => $table ) {
		$to = wpshq_restore_table( $c, $back ? 'o' : 'n', $i );
		unset( $next[ $table['name'] ] );
		if ( isset( $there[ $to ] ) ) {
			$next[ $table['name'] ] = $to;
		}
	}
	return array( $live, $next );
}

/**
 * Takes the connections of apps along to the database that comes in: from the one the site uses now, never from a backup.
 * A connection that was ended since the backup stays ended, one that is in use goes on, and none gains rights with a role
 * from another day. Runs again without a change when it was cut off.
 *
 * What a connection may do is in its user's details, one table for a whole network. The sign-ins themselves, the approvals
 * and the options are each site's own.
 *
 * @param array   $c      Context.
 * @param array[] $tables From wpshq_restore_tables().
 * @param bool    $back   To the old tables.
 * @throws WPSHQ_Restore_Stop When it can't be noted which passwords came in.
 */
function wpshq_restore_carry( $c, $tables, $back ) {
	$db                  = $c['db'];
	$site                = $c['site'];
	list( $live, $next ) = wpshq_restore_before_after( $c, $tables, $back );
	$prefixes            = wpshq_restore_prefixes( $site, array_keys( $live + $next ) );
	$users               = array( $live[ $site['users'] ] ?? null, $next[ $site['users'] ] ?? null );
	$meta                = array( $live[ $site['usermeta'] ] ?? null, $next[ $site['usermeta'] ] ?? null );
	// Where they are kept in another database nobody can say who is who, or who gains rights: then no connection comes along.
	$known = in_array( null, array_merge( $users, $meta ), true ) ? array() : array_column( wpshq_backup_query( $db, "SELECT a.ID, a.user_login FROM $users[0] a JOIN $users[1] b ON a.ID = b.ID AND BINARY a.user_login = BINARY b.user_login" )->fetch_all(), 1, 0 );
	$was   = $meta[0] ? wpshq_restore_connections( $db, $prefixes, $meta[0] ) : array();
	$will  = $meta[1] ? wpshq_restore_connections( $db, $prefixes, $meta[1] ) : array();
	$roles = array();
	$super = array();
	foreach ( array( $live, $next ) as $i => $names ) {
		$super[ $i ] = wpshq_restore_super( $db, $site, array_fill_keys( $names, true ), $names[ $site['prefix'] . 'sitemeta' ] ?? '' );
		foreach ( $prefixes as $prefix ) {
			$roles[ $i ][ $prefix ] = isset( $names[ $prefix . 'options' ] ) ? wpshq_restore_roles( $db, $prefix, $names[ $prefix . 'options' ] ) : array();
		}
	}
	// Whether a user can do more than now afterwards, on any site.
	$gain    = function ( $user ) use ( $known, $was, $will, $roles, $super, $prefixes ) {
		if ( isset( $super[0][ $known[ $user ] ] ) ) {
			return false;
		}
		if ( isset( $super[1][ $known[ $user ] ] ) ) {
			return true;
		}
		foreach ( $prefixes as $prefix ) {
			$caps = $prefix . 'capabilities';
			if ( array_diff_key( wpshq_restore_caps( $roles[1][ $prefix ], $will[ $user ][ $caps ][1] ?? array() ), wpshq_restore_caps( $roles[0][ $prefix ], $was[ $user ][ $caps ][1] ?? array() ) ) ) {
				return true;
			}
		}
		return false;
	};
	$gains   = array();
	$carries = function ( $user, $id ) use ( $known, $was, $will, $back, $gain, &$gains ) {
		if ( ! isset( $known[ $user ] ) ) {
			return false;
		}
		if ( ! empty( $was[ $user ]['cm_mcp_operator'][1][ $id ] ) || ( $back && isset( $will[ $user ]['cm_mcp_scopes'][1][ $id ] ) ) ) {
			return true; // The app's own, or one that had these rights before the restore.
		}
		$gains[ $user ] ??= $gain( $user );
		return ! $gains[ $user ];
	};
	if ( $meta[1] && $meta[1] !== $meta[0] ) {
		// Everybody signs in again: a session that was ended since the backup, or since the switch, must not come back.
		wpshq_restore_change( $db, "DELETE FROM $meta[1] WHERE meta_key = 'session_tokens'" );
		$file    = $c['work'] . '/brought';
		$brought = $back ? json_decode( (string) @file_get_contents( $file ), true ) : null;
		$brought = wpshq_restore_carry_users( $db, $meta[1], $was, $will, $carries, $known, $brought );
		if ( ! $back && false === file_put_contents( $file, json_encode( $brought ) ) ) { // phpcs:ignore WordPress.WP.AlternativeFunctions
			throw new WPSHQ_Restore_Stop( 'disk_full' );
		}
	}
	// On a network this one is kept for all sites.
	$from = $live[ $site['prefix'] . 'sitemeta' ] ?? null;
	$to   = $next[ $site['prefix'] . 'sitemeta' ] ?? null;
	if ( ! empty( $site['multisite'] ) && $from && $to && $from !== $to ) {
		wpshq_restore_change( $db, "DELETE FROM $to WHERE meta_key = 'wpshq_mcp_parked'" );
		wpshq_restore_change( $db, "INSERT INTO $to (site_id, meta_key, meta_value) SELECT site_id, meta_key, meta_value FROM $from WHERE meta_key = 'wpshq_mcp_parked'" );
	}
	$moved = wpshq_restore_other_addresses( $db, $site, $live, $next );
	foreach ( $prefixes as $prefix ) {
		$to = $next[ $prefix . 'options' ] ?? null;
		if ( $to && ( $live[ $prefix . 'options' ] ?? null ) !== $to ) {
			if ( isset( $live[ $prefix . 'options' ] ) && ! isset( $moved[ $prefix ] ) ) {
				wpshq_restore_carry_options( $db, $live[ $prefix . 'options' ], $to );
			} elseif ( ! $back || isset( $moved[ $prefix ] ) ) {
				// Nobody lets apps in on this site today, whatever the one with its number does.
				wpshq_restore_change( $db, "DELETE FROM $to WHERE option_name IN ('cm_mcp_enabled', 'wpshq_mcp_parked')" );
			}
			if ( ! $back ) {
				wpshq_restore_end_allowances( $db, $to );
			}
		}
		$to = $next[ $prefix . 'cm_ai_log' ] ?? null;
		if ( ! $back && $to && ( $live[ $prefix . 'cm_ai_log' ] ?? null ) !== $to ) {
			wpshq_restore_end_approvals( $db, $to );
		}
		$to = $next[ $prefix . 'cm_mcp_oauth_tokens' ] ?? null;
		if ( $to && ( $live[ $prefix . 'cm_mcp_oauth_tokens' ] ?? null ) !== $to ) {
			wpshq_restore_carry_tokens( $c, isset( $moved[ $prefix ] ) ? null : $live[ $prefix . 'cm_mcp_oauth_tokens' ] ?? null, $to, $back, $carries, fn( $user, $id ) => isset( $known[ $user ], $was[ $user ]['cm_mcp_scopes'][1][ $id ] ) );
		}
	}
}

/**
 * In place of wpshq_restore_carry() for a site that was down: nobody can say which of its connections and passwords were
 * still good, and some may be of whoever broke in. So none comes in, neither from the backup nor from the tables that are
 * there. The old tables come back as they were, but without sessions.
 *
 * @param array   $c      Context.
 * @param array[] $tables From wpshq_restore_tables().
 * @param bool    $back   To the old tables.
 */
function wpshq_restore_carry_nothing( $c, $tables, $back ) {
	$db                  = $c['db'];
	$site                = $c['site'];
	list( $live, $next ) = wpshq_restore_before_after( $c, $tables, $back );
	$new                 = array_diff_assoc( $next, $live );
	$keys                = array_map( 'wpshq_backup_quote', array_merge( array( 'session_tokens' ), $back ? array() : array_merge( WPSHQ_RESTORE_META, array( '_application_passwords' ) ) ) );
	if ( isset( $new[ $site['usermeta'] ] ) ) {
		wpshq_restore_change( $db, 'DELETE FROM ' . $new[ $site['usermeta'] ] . ' WHERE meta_key IN (' . implode( ', ', $keys ) . ')' );
	}
	if ( $back ) {
		return;
	}
	if ( isset( $new[ $site['prefix'] . 'sitemeta' ] ) ) {
		wpshq_restore_change( $db, 'DELETE FROM ' . $new[ $site['prefix'] . 'sitemeta' ] . " WHERE meta_key = 'wpshq_mcp_parked'" );
	}
	foreach ( $new as $name => $to ) {
		if ( wpshq_backup_is_sign_ins( (string) $name ) ) {
			wpshq_restore_change( $db, "DELETE FROM $to" );
		}
	}
	foreach ( wpshq_restore_prefixes( $site, array_keys( $next ) ) as $prefix ) {
		if ( isset( $new[ $prefix . 'options' ] ) ) {
			wpshq_restore_end_allowances( $db, $new[ $prefix . 'options' ] );
			wpshq_restore_change( $db, 'DELETE FROM ' . $new[ $prefix . 'options' ] . " WHERE option_name = 'wpshq_mcp_parked'" );
		}
		if ( isset( $new[ $prefix . 'cm_ai_log' ] ) ) {
			wpshq_restore_end_approvals( $db, $new[ $prefix . 'cm_ai_log' ] );
		}
	}
}

/**
 * The sites of a network that are at another address before and after: numbers are given again, so it is another site.
 *
 * @param mysqli   $db   Connection.
 * @param array    $site prefix and multisite.
 * @param string[] $live From wpshq_restore_before_after().
 * @param string[] $next As well.
 * @return array<string, true> By prefix.
 */
function wpshq_restore_other_addresses( $db, $site, $live, $next ) {
	$blogs = $site['prefix'] . 'blogs';
	if ( empty( $site['multisite'] ) || ! isset( $live[ $blogs ], $next[ $blogs ] ) || $live[ $blogs ] === $next[ $blogs ] ) {
		return array();
	}
	$out = array();
	foreach ( wpshq_backup_query( $db, "SELECT a.blog_id FROM $live[$blogs] a JOIN $next[$blogs] b ON a.blog_id = b.blog_id WHERE a.domain <> b.domain OR a.path <> b.path" )->fetch_all() as list( $id ) ) {
		$out[ $site['prefix'] . $id . '_' ] = true;
	}
	return $out;
}

/**
 * The part of wpshq_restore_carry() for the sign-ins of one site.
 *
 * @param array       $c       Context.
 * @param string|null $from    Quoted name of the table in use; null when the site has none now.
 * @param string      $to      Quoted name of the table that comes in.
 * @param bool        $back    To the old tables.
 * @param callable    $carries Whether a user's connection comes along.
 * @param callable    $lasts   Whether a user and one of their connections are there now.
 */
function wpshq_restore_carry_tokens( $c, $from, $to, $back, $carries, $lasts ) {
	$db = $c['db'];
	if ( null === $from ) {
		// A site that is back. Its sign-ins of before the switch return with it, but for those that were ended since.
		foreach ( $back ? wpshq_backup_query( $db, "SELECT DISTINCT user_id, family FROM $to" )->fetch_all() : array() as list( $user, $family ) ) {
			if ( ! $lasts( $user, 'oauth:' . $family ) ) {
				wpshq_restore_change( $db, "DELETE FROM $to WHERE user_id = " . (int) $user . ' AND family = ' . wpshq_backup_quote( $family ) );
			}
		}
		if ( ! $back ) {
			wpshq_restore_change( $db, "DELETE FROM $to" );
		}
		return;
	}
	if ( $back ) {
		wpshq_restore_change( $db, "DELETE FROM $to" );
	} else {
		// Not a moment without the table: an undo would take the one in use for it.
		$fresh = wpshq_restore_table( $c, 'n', 1000000 );
		$spare = wpshq_restore_table( $c, 'n', 1000001 );
		wpshq_restore_change( $db, "DROP TABLE IF EXISTS $fresh, $spare" );
		wpshq_restore_change( $db, "CREATE TABLE $fresh LIKE $from" );
		wpshq_restore_change( $db, "RENAME TABLE $to TO $spare, $fresh TO $to" );
		wpshq_restore_change( $db, "DROP TABLE $spare" );
	}
	foreach ( wpshq_backup_query( $db, "SELECT DISTINCT user_id, family FROM $from" )->fetch_all() as list( $user, $family ) ) {
		if ( $carries( $user, 'oauth:' . $family ) ) {
			wpshq_restore_change( $db, "INSERT INTO $to SELECT * FROM $from WHERE user_id = " . (int) $user . ' AND family = ' . wpshq_backup_quote( $family ) );
		}
	}
}

// What each connection may do, by its id, in the user's details.
const WPSHQ_RESTORE_META = array( 'cm_mcp_scopes', 'cm_mcp_toolsets', 'cm_mcp_trusted', 'cm_mcp_operator', 'cm_mcp_namespaces' );
// The app id of Application Passwords that are such connections (WPSHQ_MCP_APP_ID).
const WPSHQ_RESTORE_APP = '285c2739-211b-4f6f-98fb-121e7d24d97b';

/**
 * Connections and roles in a table of user details.
 *
 * @param mysqli   $db       Connection.
 * @param string[] $prefixes From wpshq_restore_prefixes().
 * @param string   $table    Quoted name of the table.
 * @return array<string, array<string, array{0: string, 1: array, 2: string[]}>> user => key => the value, unpacked, and the
 *                                                                               rows that hold it.
 */
function wpshq_restore_connections( $db, $prefixes, $table ) {
	$keys = array_map( 'wpshq_backup_quote', array_merge( WPSHQ_RESTORE_META, array( '_application_passwords' ), array_map( fn( $prefix ) => $prefix . 'capabilities', $prefixes ) ) );
	$out  = array();
	foreach ( wpshq_backup_query( $db, "SELECT umeta_id, user_id, meta_key, meta_value FROM $table WHERE meta_key IN (" . implode( ', ', $keys ) . ') ORDER BY umeta_id DESC' )->fetch_all() as $row ) {
		$list                      = @unserialize( (string) $row[3], array( 'allowed_classes' => false ) ); // phpcs:ignore WordPress.PHP.DiscouragedPHPFunctions.serialize_unserialize -- how WordPress stores them; no classes
		$rows                      = $out[ $row[1] ][ $row[2] ][2] ?? array();
		$out[ $row[1] ][ $row[2] ] = array( (string) $row[3], is_array( $list ) ? $list : array(), array_merge( $rows, array( $row[0] ) ) );
	}
	return $out;
}

/**
 * The roles a database knows: role => its rights.
 *
 * @param mysqli $db      Connection.
 * @param string $prefix  The site's prefix.
 * @param string $options Quoted name of its options.
 * @return array<string, array>
 */
function wpshq_restore_roles( $db, $prefix, $options ) {
	$row   = wpshq_backup_query( $db, "SELECT option_value FROM $options WHERE option_name = " . wpshq_backup_quote( $prefix . 'user_roles' ) )->fetch_row();
	$roles = $row ? @unserialize( (string) $row[0], array( 'allowed_classes' => false ) ) : array(); // phpcs:ignore WordPress.PHP.DiscouragedPHPFunctions.serialize_unserialize -- as above
	return is_array( $roles ) ? array_map(
		function ( $role ) {
			return (array) ( $role['capabilities'] ?? array() );
		},
		$roles
	) : array();
}

/**
 * Everything a user may do.
 *
 * @param array $roles From wpshq_restore_roles().
 * @param array $has   The user's roles and rights.
 * @return array<string, true>
 */
function wpshq_restore_caps( $roles, $has ) {
	$out = array();
	foreach ( array_filter( $has ) as $name => $yes ) {
		$out += array_fill_keys( array_keys( array_filter( $roles[ $name ] ?? array( $name => $yes ) ) ), true );
	}
	return $out;
}

/**
 * The part of wpshq_restore_carry() for the users' details.
 *
 * @param mysqli   $db      Connection.
 * @param string   $table   Quoted name of the table that comes in.
 * @param array    $was     Connections now, from wpshq_restore_connections().
 * @param array    $will    Connections in the table that comes in.
 * @param callable $carries Whether a user's connection comes along.
 * @param array    $known   Ids of the users who are the same person in both.
 * @param ?array   $brought On the way back: the other passwords the switch let in, as this returned them.
 * @return array<string, true> "user/uuid" of the other passwords that come in.
 */
function wpshq_restore_carry_users( $db, $table, $was, $will, $carries, $known, $brought ) {
	$in = array();
	foreach ( array_keys( $was + $will ) as $user ) {
		$user = (string) $user;
		foreach ( array_merge( WPSHQ_RESTORE_META, array( '_application_passwords' ) ) as $key ) {
			list( $value, $list ) = $was[ $user ][ $key ] ?? array( '', array() );
			$there                = $will[ $user ][ $key ] ?? array( '', array(), array() );
			if ( '_application_passwords' === $key ) {
				$ours  = function ( $item ) {
					return WPSHQ_RESTORE_APP === ( $item['app_id'] ?? '' );
				};
				$new   = array_values( array_filter( $list, fn( $item ) => $ours( $item ) && $carries( $user, $item['uuid'] ?? '' ) ) );
				$live  = array_column( $list, 'password', 'uuid' );
				$old   = array_values( array_filter( $there[1], $ours ) );
				$other = array_values( array_filter( $there[1], fn( $item ) => ! $ours( $item ) ) );
				$rest  = array();
				foreach ( $other as $item ) {
					$id = $item['uuid'] ?? '';
					// Another password comes in only if it works today as well. Back again those the switch left out return.
					if ( ( null !== $brought && ! isset( $brought[ "$user/$id" ] ) ) || ( isset( $known[ $user ], $live[ $id ] ) && ( $item['password'] ?? '' ) === $live[ $id ] ) ) {
						$rest[]            = $item;
						$in[ "$user/$id" ] = true;
					}
				}
				$list  = $new === $old && $rest === $other ? $there[1] : array_merge( $rest, $new );
				$value = $list === $there[1] ? $there[0] : serialize( $list ); // phpcs:ignore WordPress.PHP.DiscouragedPHPFunctions.serialize_serialize -- how WordPress stores them
			} else {
				$new   = array_filter( $list, fn( $id ) => $carries( $user, $id ), ARRAY_FILTER_USE_KEY );
				$value = $new === $list ? $value : serialize( $new ); // phpcs:ignore WordPress.PHP.DiscouragedPHPFunctions.serialize_serialize -- as above
				$list  = $new;
			}
			$rows = $there[2];
			$row  = array_pop( $rows ); // The first one is the one WordPress reads.
			if ( $rows ) {
				wpshq_restore_change( $db, "DELETE FROM $table WHERE umeta_id IN (" . implode( ', ', array_map( 'intval', $rows ) ) . ')' );
			}
			if ( null === $row && $list ) {
				wpshq_restore_change( $db, "INSERT INTO $table (user_id, meta_key, meta_value) VALUES (" . (int) $user . ', ' . wpshq_backup_quote( $key ) . ', ' . wpshq_backup_quote( $value ) . ')' );
			} elseif ( null !== $row && $value !== $there[0] && ( $list || $there[1] ) ) { // An empty list stays as it was written.
				wpshq_restore_change( $db, $list ? "UPDATE $table SET meta_value = " . wpshq_backup_quote( $value ) . ' WHERE umeta_id = ' . (int) $row : "DELETE FROM $table WHERE umeta_id = " . (int) $row );
			}
		}
	}
	return $in;
}

/**
 * The part of wpshq_restore_carry() for a site's options: whether apps may connect at all, and passwords that wait while the
 * plugin is off.
 *
 * @param mysqli $db   Connection.
 * @param string $from Quoted name of the table in use.
 * @param string $to   Quoted name of the table that comes in.
 */
function wpshq_restore_carry_options( $db, $from, $to ) {
	foreach ( array( 'cm_mcp_enabled', 'cm_mcp_oauth_db_version', 'wpshq_mcp_parked' ) as $name ) {
		$name = wpshq_backup_quote( $name );
		$now  = wpshq_backup_query( $db, "SELECT option_value, autoload FROM $from WHERE option_name = $name" )->fetch_row();
		$then = wpshq_backup_query( $db, "SELECT option_value, autoload FROM $to WHERE option_name = $name" )->fetch_row();
		if ( $now === $then ) {
			continue;
		}
		if ( ! $now ) {
			wpshq_restore_change( $db, "DELETE FROM $to WHERE option_name = $name" );
		} elseif ( $then ) {
			wpshq_restore_change( $db, "UPDATE $to SET option_value = " . wpshq_backup_quote( $now[0] ) . ', autoload = ' . wpshq_backup_quote( $now[1] ) . " WHERE option_name = $name" );
		} else {
			wpshq_restore_change( $db, "INSERT INTO $to (option_name, option_value, autoload) VALUES ($name, " . wpshq_backup_quote( $now[0] ) . ', ' . wpshq_backup_quote( $now[1] ) . ')' );
		}
	}
}

/**
 * Allowances of an hour and links to sign in end with a restore.
 *
 * @param mysqli $db      Connection.
 * @param string $options Quoted name of the options that come in.
 */
function wpshq_restore_end_allowances( $db, $options ) {
	foreach ( array( 'cm_ai_similar_', '_transient_cm_login_link_', '_transient_timeout_cm_login_link_' ) as $start ) {
		wpshq_restore_change( $db, "DELETE FROM $options WHERE LEFT(option_name, " . strlen( $start ) . ') = ' . wpshq_backup_quote( $start ) );
	}
}

/**
 * What was approved at the time of the backup may have been used since.
 *
 * @param mysqli $db  Connection.
 * @param string $log Quoted name of the log that comes in.
 */
function wpshq_restore_end_approvals( $db, $log ) {
	wpshq_restore_change( $db, "UPDATE $log SET status = 'expired' WHERE status IN ('pending', 'approved')" );
}

/**
 * Deletes the old files and tables: the restore stays.
 *
 * @param array $c Context.
 * @return array
 * @throws WPSHQ_Restore_Stop When the site is not switched.
 */
function wpshq_restore_keep( $c ) {
	if ( ! in_array( wpshq_restore_journal( $c )['phase'], array( 'S', 'K' ), true ) ) {
		throw new WPSHQ_Restore_Stop( 'not_switched' );
	}
	return wpshq_restore_end( $c, 'K' );
}

/**
 * Deletes everything that was sent. The site is as it was.
 *
 * @param array $c Context.
 * @return array
 * @throws WPSHQ_Restore_Stop When the site is switched, or half.
 */
function wpshq_restore_discard( $c ) {
	if ( ! in_array( wpshq_restore_journal( $c )['phase'], array( '0', 'U', 'X' ), true ) ) {
		throw new WPSHQ_Restore_Stop( 'switched' );
	}
	return wpshq_restore_end( $c, 'X' );
}

/**
 * Ends the restore, for good.
 *
 * @param array  $c     Context.
 * @param string $phase "K" or "X".
 * @return array done, and wait: seconds until it can be, while PHP may still remember a .user.ini that is gone.
 */
function wpshq_restore_end( $c, $phase ) {
	$journal = wpshq_restore_journal( $c );
	if ( ! wpshq_restore_is_undecided( $c ) ) {
		wpshq_restore_db( $c );
	}
	$last  = wpshq_restore_order( $c );
	$goes  = array_keys( 'K' === $phase ? array_intersect( $last[1], array( 'stays' ) ) : array_intersect( $last[0] + $last[1], array( 'named', 'holds' ) ) );
	$marks = substr( (string) @file_get_contents( $c['work'] . '/journal' ), WPSHQ_RESTORE_HEAD );
	$plan  = $goes ? @fopen( wpshq_restore_kept( $c, 'files', 'part' ), 'rb' ) : false;
	$named = wpshq_restore_named( $c['site']['roots']['wordpress'] );
	$back  = array();
	$n     = 0;
	while ( $plan && false !== ( $line = fgets( $plan ) ) ) { // phpcs:ignore Generic.CodeAnalysis.AssignmentInCondition
		++$n;
		if ( ! in_array( $n, $goes, true ) || ( $marks[ $n - 1 ] ?? '-' ) !== ( 'K' === $phase ? 'd' : 'u' ) ) {
			continue;
		}
		$line = wpshq_restore_line( $c, $line );
		$kept = wpshq_restore_kept( $c, $n, 'gone' === $line['k'] ? 'old' : 'part' );
		// Whoever has PHP run it again since, needs it.
		$used = array_filter( $named, fn( $name ) => wpshq_backup_inside( $name, $line['full'] ) );
		if ( ! $used && '' === wpshq_restore_kind( $kept ) && '' !== wpshq_restore_kind( $line['full'] ) ) {
			$back[ $n ] = array( $line, $kept );
		}
	}
	wpshq_restore_phase( $c, $phase ); // Nothing before this may note it: after it there is no way back.
	$wait = $back && in_array( PHP_SAPI, array( 'fpm-fcgi', 'cgi-fcgi', 'litespeed' ), true ) ? $journal['since'] + (int) ini_get( 'user_ini.cache_ttl' ) + 5 - time() : 0;
	if ( $wait > 0 ) {
		return array(
			'done' => false,
			'wait' => min( $wait, 3600 ),
		);
	}
	foreach ( array_reverse( $back, true ) as $n => list( $line, $kept ) ) { // What is in a folder before the folder.
		wpshq_restore_rename( $line, $kept, true );
	}
	if ( $c['db'] && ! wpshq_restore_is_heard( $c ) ) {
		@unlink( $c['site']['places']['content'] . '/wpshq-restore-done.php' );
	}
	$done = wpshq_restore_clean( $c );
	if ( $done && 'X' === $phase && ! empty( $c['site']['hand'] ) ) {
		array_map( fn( $dir ) => @rmdir( $dir ), array_reverse( $c['site']['made'] ) ); // Only empty ones go.
	}
	return array( 'done' => $done );
}

/**
 * Whether the note of wpshq_restore_tell_connector() will be found: a WordPress is there, and a plugin with the connector is
 * active in its database.
 *
 * @param array $c Context.
 * @return bool
 */
function wpshq_restore_is_heard( $c ) {
	$tables = array( 'options' => "SELECT option_value FROM %s WHERE option_name = 'active_plugins'" );
	if ( ! empty( $c['site']['multisite'] ) ) {
		$tables['sitemeta'] = "SELECT meta_value FROM %s WHERE meta_key = 'active_sitewide_plugins'";
	}
	$active = '';
	foreach ( $tables as $name => $sql ) {
		try {
			$active .= wpshq_backup_query( $c['db'], sprintf( $sql, wpshq_backup_name( $c['site']['prefix'] . $name ) ) )->fetch_row()[0] ?? '';
		} catch ( RuntimeException $e ) {
			continue; // No such table: nothing is active.
		}
	}
	preg_match_all( '#"([^"/]+)/[^"]+\.php"#', $active, $found );
	foreach ( is_file( $c['site']['roots']['wordpress'] . '/wp-load.php' ) ? $c['site']['places']['own'] : array() as $dir ) { // One of them is the folder of the plugins.
		foreach ( $found[1] as $name ) {
			if ( is_file( $dir . '/' . $name . '/connector/connector.php' ) ) {
				return true;
			}
		}
	}
	return false;
}

/**
 * Whether nobody chose a database yet, so nothing of this restore can be in one.
 *
 * @param array $c Context.
 * @return bool
 */
function wpshq_restore_is_undecided( $c ) {
	return ! empty( $c['site']['hand'] ) && empty( $c['site']['db'] ) && ! $c['db'];
}

/**
 * Deletes this restore's tables and its working folder, as far as the time allows. What says how far it is goes last.
 *
 * @param array $c Context.
 * @return bool Whether all of it is gone.
 */
function wpshq_restore_clean( $c ) {
	if ( wpshq_restore_is_undecided( $c ) ) {
		return wpshq_restore_remove_work( $c );
	}
	$db = wpshq_restore_db( $c );
	wpshq_restore_maintenance( $c, false );
	return wpshq_restore_drop_tables( $c, $db ) && wpshq_restore_remove_work( $c );
}

/**
 * Deletes this restore's tables.
 *
 * @param array  $c  Context.
 * @param mysqli $db Connection.
 * @return bool False when the time is up.
 */
function wpshq_restore_drop_tables( $c, $db ) {
	$checks = wpshq_backup_query( $db, 'SELECT @@SESSION.foreign_key_checks' )->fetch_row()[0];
	wpshq_backup_query( $db, 'SET SESSION foreign_key_checks = 0' );
	foreach ( wpshq_backup_query( $db, 'SHOW TABLES' )->fetch_all() as $row ) {
		if ( wpshq_restore_is_own_table( $row[0] ) && $c['id'] === strtolower( substr( $row[0], 7, 8 ) ) ) {
			if ( wpshq_restore_late( $c ) ) {
				return false;
			}
			wpshq_backup_query( $db, 'DROP TABLE IF EXISTS ' . wpshq_backup_name( $row[0] ) );
		}
	}
	wpshq_backup_query( $db, 'SET SESSION foreign_key_checks = ' . (int) $checks );
	return true;
}

/**
 * Deletes the working folder. Without site.php nothing but this can be asked for any more, so it goes before the journal: a
 * restore without a journal looks like one that never began.
 *
 * @param array $c Context.
 * @return bool Whether it is gone.
 */
function wpshq_restore_remove_work( $c ) {
	wpshq_restore_drop_pages( $c );
	$last = array( 'site.php', 'journal', 'index.php', '.htaccess', 'web.config', 'lock' );
	while ( wpshq_restore_empty( $c, $c['work'], $last ) ) {
		if ( ! $last ) {
			return rmdir( $c['work'] );
		}
		array_shift( $last );
	}
	return false;
}

/**
 * Deletes the kept pages that wpshq_restore_page_cache() put away. Some can belong to another user of the server, and PHP may
 * rename the folder they are in but not delete them. They go back among the kept pages under a name nobody asks for, because
 * the restore would never end otherwise.
 *
 * @param array $c Context.
 */
function wpshq_restore_drop_pages( $c ) {
	$cache = array_search( 'cache', $c['site']['places']['left_out'] ?? array(), true );
	foreach ( preg_grep( '/^pages\d+$/D', (array) @scandir( $c['work'] ) ) as $name ) {
		$pages = $c['work'] . '/' . $name;
		@chmod( $pages, 0700 );
		if ( wpshq_restore_empty( $c, $pages, array() ) || wpshq_restore_late( $c ) || ! is_string( $cache ) ) {
			continue;
		}
		$aside = $cache . '/wpshq-' . bin2hex( random_bytes( 8 ) );
		if ( ( 'dir' === wpshq_backup_kind( @lstat( $cache ) ) || @mkdir( $cache ) ) && @rename( $pages, $aside ) ) {
			@chmod( $aside, 0 );
		}
	}
}

/**
 * Empties a folder without ever following a link out of it.
 *
 * @param array    $c    Context.
 * @param string   $dir  Folder (real path).
 * @param string[] $last Names to leave.
 * @return bool
 */
function wpshq_restore_empty( $c, $dir, $last ) {
	do { // Not all at once: kept pages can be more than PHP has memory for.
		$names = wpshq_backup_in(
			$dir,
			function () use ( $last ) {
				$names = array();
				$list  = @opendir( '.' );
				for ( $i = 0; $list && $i < 10000; ++$i ) {
					$names[] = readdir( $list );
				}
				return $list ? array_diff( array_filter( $names, 'is_string' ), array( '.', '..' ), $last ) : null;
			}
		);
		$gone  = is_array( $names );
		$went  = false;
		foreach ( $gone ? $names : array() as $name ) {
			if ( wpshq_restore_late( $c ) ) {
				return false;
			}
			$folder = 'dir' === wpshq_backup_kind( @lstat( $dir . '/' . $name ) );
			if ( $folder ) {
				wpshq_backup_in(
					$dir,
					function () use ( $name ) {
						return is_link( './' . $name ) || @chmod( './' . $name, 0700 );
					}
				);
				wpshq_restore_empty( $c, $dir . '/' . $name, array() );
			}
			$goes = true === wpshq_backup_in(
				$dir,
				function () use ( $name, $folder ) {
					return wpshq_restore_delete( './' . $name, $folder );
				}
			);
			$gone = $gone && $goes;
			$went = $went || $goes;
		}
	} while ( $went );
	return $gone;
}

/**
 * Deletes one thing in the folder PHP stands in.
 *
 * @param string $name   "./" and its name.
 * @param bool   $folder An empty folder.
 * @return bool
 */
function wpshq_restore_delete( $name, $folder ) {
	return $folder ? @rmdir( $name ) : @unlink( $name );
}

/**
 * "open", before the restore is locked: makes the working folder, and the folders of the site on the way to it.
 *
 * @param array      $hand From wpshq_restore_hand().
 * @param string     $work Working folder.
 * @param array|null $site What is written down already.
 * @return array What is written down now.
 * @throws WPSHQ_Restore_Stop When it can't be done here.
 */
function wpshq_restore_make_here( $hand, $work, $site ) {
	$base  = (string) wpshq_backup_real( __DIR__ );
	$found = wpshq_restore_find( $hand, $base );
	if ( ! $found || '' === $work ) {
		throw new WPSHQ_Restore_Stop( 'outside' );
	}
	foreach ( (array) @scandir( $found['content'] ) as $name ) {
		$other = $found['content'] . '/' . $name;
		if ( $other !== $work && preg_match( '/^wpshq-restore-[0-9a-f]{32}$/D', (string) $name ) && in_array( wpshq_restore_journal( array( 'work' => $other ) )['phase'], array( 'F', 'S', 'R' ), true ) ) {
			throw new WPSHQ_Restore_Stop( 'other_restore' );
		}
	}
	$about = array(
		'hand'      => true,
		'roots'     => $found['roots'],
		'places'    => $found['places'],
		'prefix'    => $hand['prefix'],
		'users'     => $hand['users'],
		'usermeta'  => $hand['usermeta'],
		'multisite' => $hand['multisite'],
	);
	if ( $site ) {
		// The same restore through a new file goes on. Another one must not take its folder.
		if ( array_intersect_key( $site, $about ) !== $about ) {
			throw new WPSHQ_Restore_Stop( 'other_restore' );
		}
		return $site;
	}
	foreach ( wpshq_restore_outside( $about ) as $dir ) {
		if ( wpshq_restore_is_others( $dir, $base, isset( $found['roots']['config'] ) ) ) {
			throw new WPSHQ_Restore_Stop( 'outside', wpshq_backup_path_out( $dir ) );
		}
	}
	$made = array();
	$ok   = true;
	foreach ( $found['roots'] + array( 'work' => $found['content'] ) as $dir ) {
		$todo = array();
		while ( '' === wpshq_restore_kind( $dir ) ) {
			array_unshift( $todo, $dir );
			$dir = dirname( $dir );
		}
		foreach ( $todo as $dir ) {
			$ok = $ok && @mkdir( $dir, 0755 ) && chmod( $dir, 0755 );
			if ( $ok ) {
				$made[] = $dir;
			}
		}
	}
	$about += array(
		'url'    => $hand['url'],
		'https'  => $hand['https'],
		'config' => ( $found['roots']['config'] ?? $base ) . '/wp-config.php',
		'others' => array(),
		'made'   => $made,
	);
	if ( ! $ok || ! wpshq_restore_make_work( $work, $about ) ) {
		if ( wpshq_backup_is_real( $work ) ) {
			wpshq_restore_empty( wpshq_restore_context( $work, $about ), $work, array() );
			@rmdir( $work );
		}
		array_map( fn( $dir ) => @rmdir( $dir ), array_reverse( $made ) );
		throw new WPSHQ_Restore_Stop( 'not_writable' );
	}
	return $about;
}

/**
 * The folders of the site that are not in its WordPress folder.
 *
 * @param array $site roots.
 * @return string[]
 */
function wpshq_restore_outside( $site ) {
	return array_values( array_filter( $site['roots'], fn( $dir ) => ! wpshq_backup_inside( $dir, $site['roots']['wordpress'] ) ) );
}

/**
 * "open": what is here, and what a person has to agree to.
 *
 * @param array $c Context.
 * @return array
 */
function wpshq_restore_open( $c ) {
	$base = $c['site']['roots']['wordpress'];
	@unlink( $c['work'] . '/tries' ); // They were for another file.
	return array(
		'outside' => array_map( 'wpshq_backup_path_out', wpshq_restore_outside( $c['site'] ) ),
		'here'    => array(
			'wordpress' => is_file( $base . '/wp-load.php' ) || is_dir( $base . '/wp-includes' ),
			'config'    => '' !== wpshq_restore_config_here( $c['site'] ),
		),
		'php'     => PHP_VERSION,
	);
}

/**
 * The wp-config.php a WordPress would find here now.
 *
 * @param array $site From wpshq_restore_site().
 * @return string '' when there is none.
 */
function wpshq_restore_config_here( $site ) {
	foreach ( array_filter( array( $site['roots']['wordpress'], $site['roots']['config'] ?? '' ) ) as $dir ) {
		if ( is_file( $dir . '/wp-config.php' ) ) {
			return $dir . '/wp-config.php';
		}
	}
	return '';
}

/**
 * The logins a request is about.
 *
 * @param array $c     Context.
 * @param array $input config and typed.
 * @return array{site: string|null, backup: string|null, logins: array<string, array<string, string>|null>} The text of each
 *               wp-config.php, and the login in each; "typed" is the one somebody typed in.
 * @throws WPSHQ_Restore_Stop When one isn't as the app sends it.
 */
function wpshq_restore_logins( $c, $input ) {
	$here   = wpshq_restore_config_here( $c['site'] );
	$code   = '' === $here ? false : @file_get_contents( $here );
	$sent   = isset( $input['config'] ) ? wpshq_restore_unpack( (array) $input['config'] ) : null;
	$logins = array(
		'site'   => false === $code ? null : wpshq_restore_config_in( $code, true ),
		'backup' => null === $sent ? null : wpshq_restore_config_in( $sent, true ),
		'typed'  => null,
	);
	if ( isset( $input['config'] ) && null === $sent ) {
		throw new WPSHQ_Restore_Stop( 'broken_piece', 'wp-config.php' );
	}
	if ( isset( $input['typed'] ) ) {
		foreach ( array( 'DB_NAME', 'DB_USER', 'DB_PASSWORD', 'DB_HOST' ) as $name ) {
			$value = $input['typed'][ $name ] ?? null;
			if ( ! is_array( $input['typed'] ) || ! is_string( $value ) || strlen( $value ) > 1024 || str_contains( $value, "\0" ) ) {
				throw new WPSHQ_Restore_Stop( 'bad_request' );
			}
			$logins['typed'][ $name ] = $value;
		}
		$logins['typed']['prefix'] = $c['site']['prefix'];
	}
	return array(
		'site'   => false === $code ? null : $code,
		'backup' => $sent,
		'logins' => $logins,
	);
}

/**
 * "login": which databases open. Writes nothing down and never shows a password.
 *
 * @param array $c     Context.
 * @param array $input config and typed.
 * @return array
 */
function wpshq_restore_login( $c, $input ) {
	return array_map(
		function ( $login ) use ( $c ) {
			if ( ! $login ) {
				return null;
			}
			$db     = wpshq_restore_connect( $login, 5 );
			$opens  = ! is_int( $db );
			$tables = $opens ? preg_grep( '/^`' . preg_quote( $c['site']['prefix'], '/' ) . '/', array_keys( wpshq_restore_there( $db ) ) ) : array();
			return array(
				'name'   => $login['DB_NAME'],
				'host'   => $login['DB_HOST'],
				'user'   => $login['DB_USER'],
				'prefix' => $login['prefix'],
				'opens'  => $opens,
				'number' => $opens ? 0 : $db,
				'tables' => count( $tables ? $tables : array() ),
			);
		},
		wpshq_restore_logins( $c, $input )['logins']
	);
}

/**
 * "use": the database the restore goes into, and what becomes of wp-config.php. A password that was typed in isn't written
 * down: the app sends it along.
 *
 * @param array $c     Context.
 * @param array $input which: site, backup or typed; replace: take the backup's wp-config.php anyway; config and typed.
 * @return array{config: string} keep, backup, changed (the backup's with the chosen login) or elsewhere (the backup's, which
 *                               takes its login from somewhere else).
 * @throws WPSHQ_Restore_Stop When that doesn't work; then nothing is written down.
 */
function wpshq_restore_use( $c, $input ) {
	wpshq_restore_before_switch( $c );
	$which = $input['which'] ?? null;
	$said  = wpshq_restore_logins( $c, $input );
	if ( ! is_string( $which ) || ! array_key_exists( $which, $said['logins'] ) ) {
		throw new WPSHQ_Restore_Stop( 'bad_request' );
	}
	$login = $said['logins'][ $which ];
	$db    = $login ? wpshq_restore_connect( $login, 10 ) : 0;
	if ( is_int( $db ) ) {
		throw new WPSHQ_Restore_Stop( 'no_database', '', $db );
	}
	$site = $c['site'];
	$same = fn( $a, $b ) => $a['DB_NAME'] === $b['DB_NAME'] && $a['DB_HOST'] === $b['DB_HOST'];
	if ( ! empty( $site['db'] ) && ! $same( $site['db'], $login ) && is_file( $c['work'] . '/filled' ) ) {
		// What was sent into the other database goes, or it would stay there for ever.
		try {
			$old = wpshq_restore_connect( wpshq_restore_chosen( $c ), 10 );
		} catch ( WPSHQ_Restore_Stop $e ) {
			$old = 0;
		}
		if ( is_int( $old ) ) {
			throw new WPSHQ_Restore_Stop( 'other_database' );
		}
		if ( ! wpshq_restore_drop_tables( $c, $old ) || ! unlink( $c['work'] . '/filled' ) ) {
			throw new WPSHQ_Restore_Stop( 'busy' );
		}
	}
	$here   = $said['logins']['site'];
	$theirs = $said['logins']['backup'];
	$config = ( $site['roots']['config'] ?? $site['roots']['wordpress'] ) . '/wp-config.php';
	if ( empty( $input['replace'] ) && $here && $same( $here, $login ) && $here['prefix'] === $site['prefix'] && wpshq_restore_config_network( (string) $said['site'] ) === $site['multisite'] && ! is_int( wpshq_restore_connect( $here, 10 ) ) ) {
		$is     = 'keep';
		$config = wpshq_restore_config_here( $site );
	} elseif ( null === $said['backup'] ) {
		throw new WPSHQ_Restore_Stop( 'missing_part', 'wp-config.php' );
	} elseif ( ! $theirs ) {
		$is = 'elsewhere';
	} elseif ( $theirs['prefix'] !== $site['prefix'] ) {
		throw new WPSHQ_Restore_Stop( 'config_unreadable', 'wp-config.php' );
	} elseif ( array_diff_assoc( $login, array( 'prefix' => $login['prefix'] ) + $theirs ) ) {
		$is = 'changed';
		if ( null === wpshq_restore_config_with( $said['backup'], $login ) ) {
			throw new WPSHQ_Restore_Stop( 'config_unreadable', 'wp-config.php' );
		}
	} else {
		$is = 'backup';
	}
	if ( 'typed' === $which ) {
		unset( $login['DB_PASSWORD'] );
	}
	$site = array(
		'db'         => $login,
		'config'     => $config,
		'config_is'  => $is,
		'config_sha' => hash( 'sha256', (string) $said['backup'] ),
		'others'     => wpshq_restore_others( $db, $site ),
	) + $site;
	// What was checked for the switch was checked for another one.
	if ( ( is_file( $c['work'] . '/journal' ) && ! unlink( $c['work'] . '/journal' ) ) || ! wpshq_restore_note( $c['work'], $site ) ) {
		throw new WPSHQ_Restore_Stop( 'not_writable' );
	}
	return array( 'config' => $is );
}

/**
 * Tables of a database that a restore of this site must not touch, though they have its prefix or a name it says are its users'.
 *
 * @param mysqli $db   Connection.
 * @param array  $site prefix, users, usermeta and multisite.
 * @return string[]
 */
function wpshq_restore_others( $db, $site ) {
	$others = array_column( wpshq_restore_left_out( $db, $site ), 'path' );
	foreach ( array(
		'users'    => 'ID, user_login, user_pass',
		'usermeta' => 'umeta_id, user_id, meta_key',
	) as $key => $columns ) {
		if ( ! str_starts_with( $site[ $key ], $site['prefix'] ) && isset( wpshq_restore_there( $db )[ wpshq_backup_name( $site[ $key ] ) ] ) ) {
			try {
				wpshq_backup_query( $db, "SELECT $columns FROM " . wpshq_backup_name( $site[ $key ] ) . ' LIMIT 0' );
			} catch ( RuntimeException $e ) {
				$others[] = $site[ $key ]; // The backup says so, but it holds something else.
			}
		}
	}
	return $others;
}

/**
 * What a database has that isn't this site's, as in backup-start. Tables of users that aren't there are nobody's.
 *
 * @param mysqli $db   Connection.
 * @param array  $site prefix, users, usermeta and multisite.
 * @return array[]
 */
function wpshq_restore_left_out( $db, $site ) {
	return array_values( array_filter( wpshq_backup_tables_of( $db, $site )['left_out'], fn( $entry ) => 'other_database' !== $entry['why'] ) );
}

/**
 * "files": what backup-list-files answers. Folders that "open" made were not there.
 *
 * @param array $c     Context.
 * @param array $input root, after and limit.
 * @return array
 * @throws WPSHQ_Restore_Stop When there is no such root or position.
 */
function wpshq_restore_list( $c, $input ) {
	$root  = $input['root'] ?? null;
	$limit = $input['limit'] ?? 2000;
	$page  = is_string( $root ) && is_int( $limit ) && $limit > 0 ? wpshq_backup_list_in( $c['site']['roots'], $c['site']['places'], $c['deadline'], $root, $input['after'] ?? null, min( $limit, 2000 ) ) : null;
	if ( null === $page ) {
		throw new WPSHQ_Restore_Stop( 'bad_request' );
	}
	if ( 'S' !== wpshq_restore_journal( $c )['phase'] ) {
		$made            = $c['site']['made'];
		$page['folders'] = array_values( array_filter( $page['folders'], fn( $folder ) => ! in_array( $c['site']['roots'][ $root ] . '/' . wpshq_backup_path_in( $folder['path'] ), $made, true ) ) );
	}
	return $page;
}

/**
 * "tables": those of the site that are there now, and the ones that aren't its own.
 *
 * @param array $c Context.
 * @return array
 */
function wpshq_restore_tables_now( $c ) {
	$db     = wpshq_restore_db( $c );
	$others = $c['site']['others'];
	$out    = array();
	foreach ( wpshq_backup_tables_of( $db, $c['site'] )['tables'] as $name => $row ) {
		if ( ! in_array( (string) $name, $others, true ) ) {
			$out[] = array(
				'name'  => (string) $name,
				'rows'  => (int) $row['table_rows'],
				'bytes' => (int) $row['data_length'],
			);
		}
	}
	return array(
		'tables'   => $out,
		'left_out' => wpshq_restore_left_out( $db, $c['site'] ),
	);
}

/**
 * "gained": what backup-start answers for "since".
 *
 * @param array $c     Context.
 * @param array $input since and last_user.
 * @return array
 * @throws WPSHQ_Restore_Stop When it doesn't say since when.
 */
function wpshq_restore_gained_since( $c, $input ) {
	$since = $input['since'] ?? null;
	$last  = $input['last_user'] ?? 0;
	if ( ! is_int( $since ) || $since < 0 || ! is_int( $last ) ) {
		throw new WPSHQ_Restore_Stop( 'bad_request' );
	}
	$db    = wpshq_restore_db( $c );
	$names = array_column( wpshq_restore_tables_now( $c )['tables'], 'name' );
	return array(
		'gained' => $names ? wpshq_restore_gained( $db, $c['site'], $since, $last ) : null,
		'ties'   => $names ? wpshq_restore_ties( $db, $names ) : null,
		'people' => $names ? wpshq_restore_people( $db, $c['site'] ) : null,
	);
}

/**
 * Who may manage the site now: a restore of a backup says who gets that back.
 *
 * @param mysqli $db   Connection.
 * @param array  $site prefix, users, usermeta and multisite.
 * @return array{last: int, admins: array[]}|null Null when the users can't be read.
 */
function wpshq_restore_people( $db, $site ) {
	try {
		return array(
			'last'   => (int) wpshq_backup_query( $db, 'SELECT MAX(ID) FROM ' . wpshq_backup_name( $site['users'] ) )->fetch_row()[0],
			'admins' => wpshq_restore_administrators( $db, $site ),
		);
	} catch ( RuntimeException $e ) {
		return null;
	}
}

// Asked for by its own address, not loaded by the connector.
if ( ! defined( 'ABSPATH' ) ) {
	$wpshq_restore_then = wpshq_restore_door( WPSHQ_RESTORE_SECRET, WPSHQ_RESTORE_EXPIRES );
	if ( $wpshq_restore_then ) {
		// Not in a function: what a wp-config.php says about the cache are often global variables.
		require __DIR__ . '/wp-load.php';
		$wpshq_restore_then();
	}
}
