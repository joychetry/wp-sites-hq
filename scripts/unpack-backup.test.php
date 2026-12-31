<?php
// SPDX-License-Identifier: GPL-3.0-or-later
// Makes backups by the format in docs/restore-by-hand.md, a good one and ones as an attacker's site would have them made, and
// unpacks them: php scripts/unpack-backup.test.php. scripts/backup-proof.sh does the same with a real one.

const ALPHABET = '0123456789ABCDEFGHJKMNPQRSTVWXYZ';
$dir = sys_get_temp_dir() . '/wpshq-unpack-' . bin2hex( random_bytes( 8 ) );
mkdir( $dir );
$key  = random_bytes( 32 );
$bits = '';
foreach ( str_split( $key . $end = hash( 'sha256', 'wpshq recovery key' . $key, true )[0] ) as $byte ) {
	$bits .= sprintf( '%08b', ord( $byte ) );
}
$words = implode( '-', str_split( implode( '', array_map( fn( $five ) => ALPHABET[ bindec( $five ) ], str_split( substr( $bits, 0, 260 ), 5 ) ) ), 4 ) );
// As a person types it: small letters, an O for a zero, an L for a one.
file_put_contents( "$dir/key", strtr( strtolower( $words ), '01', 'ol' ) . "\n" );

function seal( string $kind, string $name, string $content, bool $packed ): string {
	$nonce = random_bytes( 24 );
	return $nonce . sodium_crypto_aead_xchacha20poly1305_ietf_encrypt( $packed ? "\1" . gzdeflate( $content ) : "\0$content", "wpshq-backup-1\0$kind\0$name", $nonce, $GLOBALS['key'] );
}

/** One site with one backup. $change gets its list before it is sealed. */
function backup( string $root, callable $change ): void {
	$site = "$root/shop";
	mkdir( "$site/packs", 0700, true );
	mkdir( "$site/backups" );
	file_put_contents( "$root/wp-sites-hq-backups.json", '{}' );
	file_put_contents( "$site/about.json", json_encode( array( 'format' => 1, 'app' => 'WP Sites HQ', 'key' => substr( hash( 'sha256', 'wpshq backup key id' . $GLOBALS['key'] ), 0, 16 ), 'site' => "Shop\e[31m", 'url' => 'https://shop.example' ) ) );
	$pack  = '';
	$piece = function ( string $kind, string $content, bool $packed = true, ?string $named = null ) use ( &$pack ) {
		$hash   = hash( 'sha256', $named ?? $content, true );
		$sealed = seal( $kind, $hash, $content, $packed );
		$at     = strlen( $pack );
		$pack  .= $sealed;
		return array( rtrim( base64_encode( $hash ), '=' ), 0, $at, strlen( $sealed ), strlen( $content ) );
	};
	$file = fn( $r, $p, ...$parts ) => array( 'r' => $r, 'p' => $p, 's' => strlen( implode( '', $parts ) ), 'm' => 1000000000, 'c' => 0, 'o' => 0640, 'x' => array_map( fn( $c ) => $piece( 'file', $c ), $parts ) );
	$row  = "INSERT INTO `wp_a` (`id`,`t`) VALUES (1,'a\\'; \\\\! \\n -- `'),(2,NULL);\n";
	$list = array(
		'format'     => 1,
		'started_at' => 1800000000,
		'prefix'     => 'wp_',
		'database'   => array( 'session' => array( 'SET NAMES utf8mb4' ) ),
		'layout'     => array( 'folders' => array( 'config' => '..', 'content' => '../app' ) ),
		'packs'      => array( str_repeat( 'ab', 16 ) ),
		'files'      => array( $file( 'wordpress', 'index.php', '<?php ', '// two parts' ), $file( 'config', 'wp-config.php', 'secret' ), $file( 'content', 'b64:' . base64_encode( "bad\xff.txt" ), 'x' ), $file( 'wordpress', 'empty' ) ),
		'folders'    => array( array( 'root' => 'wordpress', 'path' => 'closed/in', 'mode' => 0500 ), array( 'root' => 'wordpress', 'path' => 'closed', 'mode' => 0500 ) ),
		'tables'     => array( array( 'name' => 'wp_a', 'structure' => "CREATE TABLE `wp_a` (\n  `id` int COMMENT 'a; b',\n  `t` text\n) /*!50100 PARTITION BY HASH (id) */", 'rows' => 2, 'done' => true, 'pieces' => array( $piece( 'rows', substr( $row, 0, 30 ), false ), $piece( 'rows', substr( $row, 30 ) ) ) ) ),
		'missing'    => array( array( 'what' => 'file', 'path' => 'cache', 'why' => 'left_out' ) ),
	);
	$list = $change( $list, $file, $piece );
	file_put_contents( "$root/evil.pack", $pack );
	file_put_contents( "$site/packs/" . str_repeat( 'ab', 16 ) . '.pack.part', $pack ); // The backup that wrote it was stopped.
	file_put_contents( "$site/backups/" . str_repeat( 'cd', 16 ) . '.list', seal( 'list', str_repeat( 'cd', 16 ), json_encode( $list ), true ) );
}

$n     = 0;
$wrong = 0;
/** What it says when it unpacks a backup changed like this, and the folder it wrote. */
function run( callable $change, string ...$more ): array {
	global $dir, $n;
	++$n;
	mkdir( "$dir/$n" );
	backup( "$dir/$n/backups", $change );
	exec( implode( ' ', array_map( 'escapeshellarg', array( PHP_BINARY, __DIR__ . '/unpack-backup.php', "$dir/$n/backups", "$dir/$n/out", '--key-file', "$dir/key", ...$more ) ) ) . ' 2>&1 </dev/null', $said, $code );
	return array( $code, implode( "\n", $said ), "$dir/$n/out" );
}
function check( string $what, bool $ok, string $said = '' ): void {
	echo $ok ? 'ok   ' : 'FAIL ', $what, $ok ? '' : ": $said", "\n";
	$GLOBALS['wrong'] += $ok ? 0 : 1;
}

list( $code, $said, $out ) = run( fn( $list ) => $list );
check( 'a good one is unpacked', 0 === $code && str_contains( $said, 'Done: 4 files, 1 tables with 2 rows' ), $said );
check( 'each file is in its place', '<?php // two parts' === @file_get_contents( "$out/files/index.php" ) && 'secret' === @file_get_contents( "$out/config/wp-config.php" ) && 'x' === @file_get_contents( "$out/content/bad\xff.txt" ) && '' === @file_get_contents( "$out/files/empty" ) );
check( 'with its time and its rights', 1000000000 === filemtime( "$out/files/index.php" ) && 0640 === ( fileperms( "$out/files/index.php" ) & 0777 ) && 0500 === ( fileperms( "$out/files/closed" ) & 0777 ) );
check( 'a table with quotes, comments and a partition is taken', str_contains( (string) file_get_contents( "$out/database.sql" ), "PARTITION BY HASH (id) */;\nINSERT INTO `wp_a`" ) );
check( 'and what is not in it is said', str_contains( $said, 'not in the backup: file cache (left_out)' ), $said );
check( 'nothing is said of lists when there were none', ! str_contains( $said, 'the lists' ), $said );
check( 'a name can not talk to the terminal', ! str_contains( $said, "\e" ) );

$left = fn( $list ) => array(
	'leave_out' => array( 'types' => array( '.zip' ), 'folders' => array( 'wp-content/uploads/old' ) ),
	'left'      => array( array( 'r' => 'wordpress', 'p' => "a\e[31m.zip", 's' => 1048576 ), array( 'r' => 'uploads', 'p' => 'old/film.mov', 's' => 2097152 ), array( 'r' => 'content', 'p' => 'b64:' . base64_encode( "\xff.zip" ), 's' => 1 ) ),
) + $list;
list( $code, $said ) = run( $left );
check( 'how many files the lists left out is said', 0 === $code && str_contains( $said, '3 files with 3.0 MB are not in the backup, because the lists in WP Sites HQ left them out: .zip, wp-content/uploads/old' ) && ! str_contains( $said, 'film.mov' ), $said );
list( $code, $said ) = run( $left, '--left-out' );
check( 'and each is named if asked for', 0 === $code && str_contains( $said, 'left out: a?[31m.zip' ) && str_contains( $said, 'left out: wp-content/uploads/old/film.mov' ) && str_contains( $said, 'left out: wp-content/b64:/y56aXA=' ), $said );

$named = fn( $root, $path ) => fn( $list, $file ) => array( 'files' => array( $file( $root, $path, 'evil' ) ) ) + $list;
$evil  = array(
	'../evil'            => $named( 'wordpress', '../evil' ),
	'a/../../evil'       => $named( 'wordpress', 'a/../../evil' ),
	'/tmp/evil'          => $named( 'wordpress', '/evil' ),
	'a//evil'            => $named( 'wordpress', 'a//evil' ),
	'./evil'             => $named( 'wordpress', './evil' ),
	'.. as base64'       => $named( 'wordpress', 'b64:' . base64_encode( '../evil' ) ),
	'a zero byte'        => $named( 'wordpress', "evil\0.txt" ),
	'an unknown root'    => $named( '../..', 'evil' ),
	'a folder elsewhere' => fn( $list ) => array( 'folders' => array( array( 'root' => 'wordpress', 'path' => '../../evil', 'mode' => 0755 ) ) ) + $list,
	'the same twice'     => fn( $list, $file ) => array( 'files' => array( $file( 'wordpress', 'evil', 'a' ), $file( 'wordpress', 'evil', 'b' ) ) ) + $list,
	'a pack elsewhere'   => fn( $list ) => array( 'packs' => array( '../../evil' ) ) + $list,
	'a name that lies'   => function ( $list, $file, $piece ) {
		$list['files'][1]['x'] = array( $piece( 'file', 'secret', true, 'other' ) );
		return $list;
	},
	'a size that lies'   => function ( $list ) {
		$list['files'][0]['s'] = 5;
		return $list;
	},
);
$sql = fn( $structure, $rows = '' ) => fn( $list, $file, $piece ) => array( 'tables' => array( array( 'name' => 'wp_a', 'structure' => $structure, 'rows' => 1, 'done' => true, 'pieces' => '' === $rows ? array() : array( $piece( 'rows', $rows ) ) ) ) ) + $list;
$good = 'CREATE TABLE `wp_a` (`id` int)';
$evil += array(
	'a command of the mysql program'      => $sql( 'CREATE TABLE `wp_a` (`id` int) \! touch evil' ),
	'a second statement'                  => $sql( "$good; DROP DATABASE mysql" ),
	'another statement'                   => $sql( "system touch evil" ),
	'a table of another name'             => $sql( 'CREATE TABLE `mysql`.`user` (`id` int)' ),
	'a comment that hides a quote'        => $sql( "$good /* ' */" ),
	'a quote that is never closed'        => $sql( "$good COMMENT 'x" ),
	'rows that are a command'             => $sql( $good, "system touch evil;\n" ),
	'rows with a command after them'      => $sql( $good, "INSERT INTO `wp_a` (`id`) VALUES (1) \\! touch evil;\n" ),
	'rows with a second statement'        => $sql( $good, "INSERT INTO `wp_a` (`id`) VALUES (1); DROP TABLE x;\n" ),
	'rows for another table'              => $sql( $good, "INSERT INTO `wp_b` (`id`) VALUES (1);\n" ),
	'rows that end in the middle'         => $sql( $good, "INSERT INTO `wp_a` (`id`) VALUES (1);" ),
	'a session that is something else'    => fn( $list ) => array( 'database' => array( 'session' => array( 'SET NAMES utf8mb4; DROP DATABASE x' ) ) ) + $list,
	'a table something is missing from'   => fn( $list ) => array( 'tables' => array( array( 'error' => 'timeout' ) + $list['tables'][0] ) ) + $list,
);
foreach ( $evil as $what => $change ) {
	list( $code, $said, $out ) = run( $change );
	$found = array_filter( array_merge( glob( dirname( $out ) . '/evil*' ), glob( "$dir/evil*" ), glob( '/evil*' ) ) );
	check( "refused: $what", 1 === $code && ! str_contains( $said, 'Done:' ) && ! preg_match( '/Warning|Fatal|Deprecated/', $said ) && ! $found, $said );
}

exec( 'chmod -R u+rwX ' . escapeshellarg( $dir ) . ' && rm -rf ' . escapeshellarg( $dir ) );
echo $wrong ? "$wrong wrong\n" : "all good\n";
exit( $wrong ? 1 : 0 );
