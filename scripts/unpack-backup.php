<?php
// SPDX-License-Identifier: GPL-3.0-or-later
// Unpacks a backup made by WP Sites HQ, without WP Sites HQ: its files into folders, its database into database.sql.
//
//   php unpack-backup.php <backup folder> <empty target folder> [--key-file <file>] [--left-out]
//
// It needs PHP 8 with sodium and zlib and nothing else, shows the sites and backups in the folder, asks which one, and
// asks for the recovery key. --left-out names each file that a list in the app left out. The backup folder is only read. docs/restore-by-hand.md says what to do with the result and
// describes the format.
//
// Every part is checked. A backup may come from a site that was broken into: nothing in it can write outside of the target
// folder, and database.sql holds nothing but tables and their rows.

declare(strict_types=1);

const LETTERS = '0123456789ABCDEFGHJKMNPQRSTVWXYZ';
const PIECE   = 4 * 1024 * 1024;
const SEAL    = 24 + 1 + 16;
// The folders a site can have its files in, and what they are called here.
const PLACES = array(
	'wordpress'  => 'files',
	'config'     => 'config',
	'content'    => 'content',
	'plugins'    => 'plugins',
	'mu-plugins' => 'mu-plugins',
	'uploads'    => 'uploads',
);

class Problem extends Exception {}

/** A name out of the backup, for the screen: no control characters. */
function shown( string $text ): string {
	return preg_replace( '/[\x00-\x1f\x7f]|\xc2[\x80-\x9f]/', '?', $text );
}

function say( string $line = '' ): void {
	echo $line, "\n";
}

function ask( string $question ): string {
	echo $question, ' ';
	$line = fgets( STDIN );
	if ( false === $line ) {
		throw new Problem( 'No answer came.' );
	}
	return trim( $line );
}

/** One of them, by its number. */
function choose( string $what, array $names ): int {
	foreach ( $names as $i => $name ) {
		say( sprintf( '  %d. %s', $i + 1, $name ) );
	}
	if ( count( $names ) === 1 ) {
		return 0;
	}
	for ( ;; ) {
		$n = ask( "Which $what? Type its number:" );
		if ( ctype_digit( $n ) && isset( $names[ (int) $n - 1 ] ) ) {
			return (int) $n - 1;
		}
		say( 'There is none with that number.' );
	}
}

/** The 32 bytes of a recovery key: 13 groups of 4 letters and digits. The last 4 of its 260 bits catch slips. */
function key_from( string $words ): string {
	$words = strtr( strtoupper( preg_replace( '/[\s-]/', '', $words ) ), 'OIL', '011' );
	if ( strlen( $words ) !== 52 || strspn( $words, LETTERS ) !== 52 ) {
		throw new Problem( 'That is not a recovery key. It has 13 groups of 4 letters and digits, and no U.' );
	}
	$bits = '';
	foreach ( str_split( $words ) as $letter ) {
		$bits .= sprintf( '%05b', strpos( LETTERS, $letter ) );
	}
	$bytes = implode( '', array_map( fn( $byte ) => chr( bindec( $byte ) ), str_split( substr( $bits, 0, 256 ), 8 ) ) );
	if ( substr( $bits, 256 ) !== sprintf( '%04b', ord( hash( 'sha256', 'wpshq recovery key' . $bytes, true )[0] ) >> 4 ) ) {
		throw new Problem( "A letter or digit of the recovery key isn't right. Compare it with what you saved." );
	}
	return $bytes;
}

/** Null when a byte of it differs, or when it is something else than it should be. */
function open_sealed( string $key, string $kind, string $name, string $sealed, int $most ): ?string {
	if ( strlen( $sealed ) < SEAL ) {
		return null;
	}
	$plain = sodium_crypto_aead_xchacha20poly1305_ietf_decrypt( substr( $sealed, 24 ), "wpshq-backup-1\0$kind\0$name", substr( $sealed, 0, 24 ), $key );
	if ( false === $plain || '' === $plain ) {
		return null;
	}
	if ( "\1" !== $plain[0] ) {
		$plain = substr( $plain, 1 );
	} else {
		$plain = @gzinflate( substr( $plain, 1 ), $most );
	}
	return false === $plain || strlen( $plain ) > $most ? null : $plain;
}

/** Reads pieces out of the packs of one site. */
class Pieces {
	/** @var resource|null */
	private $file = null;
	private string $pack = '';

	public function __construct( private string $dir, private string $key, private array $packs ) {}

	public function read( string $kind, mixed $piece, string $of ): string {
		[ $hash, $pack, $at, $len, $size ] = is_array( $piece ) && count( $piece ) === 5 ? $piece : array( null, null, null, null, null );
		$name = $this->packs[ $pack ] ?? '';
		$hash = is_string( $hash ) ? base64_decode( $hash, true ) : false;
		if ( ! is_string( $name ) || ! preg_match( '/^[0-9a-f]{32}$/D', $name ) || false === $hash || ! is_int( $at ) || $at < 0
			|| ! is_int( $len ) || $len < SEAL || $len > PIECE + SEAL || ! is_int( $size ) || $size > PIECE ) {
			throw new Problem( "The list of the backup can't be read: $of" );
		}
		if ( $name !== $this->pack ) {
			$this->pack = $name;
			// The pack a backup was writing when it was stopped keeps its first name.
			$path       = "$this->dir/packs/$name.pack";
			$this->file = @fopen( $path, 'rb' ) ?: @fopen( "$path.part", 'rb' ) ?: null;
		}
		if ( ! $this->file ) {
			throw new Problem( "packs/$name.pack is missing or can't be read. $of is in it." );
		}
		$sealed = 0 === fseek( $this->file, $at ) ? stream_get_contents( $this->file, $len ) : '';
		$plain  = open_sealed( $this->key, $kind, $hash, (string) $sealed, $size );
		if ( null === $plain || strlen( $plain ) !== $size || ! hash_equals( $hash, hash( 'sha256', $plain, true ) ) ) {
			throw new Problem( "packs/$name.pack is damaged at byte $at. $of is in it." );
		}
		return $plain;
	}
}

/** Where something of the backup goes, below the target folder. Anything that could lead elsewhere is refused. */
function place( string $target, mixed $root, mixed $path ): string {
	$name = is_string( $path ) ? shown( $path ) : '?';
	if ( is_string( $path ) && str_starts_with( $path, 'b64:' ) ) {
		$path = base64_decode( substr( $path, 4 ), true );
	}
	if ( ! is_string( $root ) || ! isset( PLACES[ $root ] ) || ! is_string( $path ) ) {
		throw new Problem( "The backup has a folder this program doesn't know: $name" );
	}
	$parts = '' === $path ? array() : explode( '/', $path );
	foreach ( $parts as $part ) {
		if ( '' === $part || '.' === $part || '..' === $part || str_contains( $part, "\0" ) ) {
			throw new Problem( "The backup has a name that leads out of its folder: $name" );
		}
		// What Windows takes for a drive, a folder, a second stream or a device.
		if ( '\\' === DIRECTORY_SEPARATOR && preg_match( '/[\\\\:*?"<>|\x01-\x1f]|[. ]$|^(?:con|prn|aux|nul|com\d|lpt\d)(?:\.|$)/iD', $part ) ) {
			throw new Problem( "Windows can't have a file or folder of this name: $name. Unpack this backup on Linux or macOS." );
		}
	}
	return implode( '/', array( $target, PLACES[ $root ], ...$parts ) );
}

/** Makes a folder and those above it. The target was empty, so a link in the way is somebody else's. */
function make_folder( string $target, string $dir ): void {
	static $made = array();
	if ( $dir === $target || isset( $made[ $dir ] ) ) {
		return;
	}
	make_folder( $target, dirname( $dir ) );
	if ( ! @mkdir( $dir ) ) {
		throw new Problem( 'This folder could not be made: ' . shown( $dir ) );
	}
	$made[ $dir ] = true;
}

/** @param resource $h */
function write( $h, string $bytes, string $to ): void {
	if ( @fwrite( $h, $bytes ) !== strlen( $bytes ) ) {
		throw new Problem( 'This could not be written, the disk may be full: ' . shown( $to ) );
	}
}

/**
 * One statement as the mysql program would read it: nothing outside of quotes that ends it, hides something or is a command
 * of that program itself. It has one that runs programs.
 */
function check_statement( string $sql, string $begins, string $of ): void {
	$plain = preg_replace( '/\'(?:[^\'\\\\]++|\\\\.)*+\'|"(?:[^"\\\\]++|\\\\.)*+"|`[^`]*+`/s', '?', $sql );
	if ( ! str_starts_with( $sql, $begins ) || null === $plain || preg_match( '~[\'"`;#\\\\\0]|--|/\*(?!!\d{5,6}\b)~', $plain ) ) {
		throw new Problem( "The backup has something in its database that isn't a table or its rows: $of" );
	}
}

/** @param resource $sql */
function unpack_table( $sql, array $t, Pieces $pieces, string $to ): void {
	$name  = is_string( $t['name'] ?? null ) ? $t['name'] : '';
	$shown = 'The table ' . shown( $name );
	$quote = '`' . str_replace( '`', '``', $name ) . '`';
	if ( isset( $t['error'] ) || ! ( $t['done'] ?? false ) ) {
		throw new Problem( "$shown isn't whole in this backup." );
	}
	$structure = (string) ( $t['structure'] ?? '' );
	check_statement( $structure, "CREATE TABLE $quote (", $shown );
	write( $sql, "\n$structure;\n", $to );
	$rest = '';
	foreach ( $t['pieces'] ?? array() as $piece ) {
		// One INSERT per line. One can go on in the next piece.
		$rest .= $pieces->read( 'rows', $piece, $shown );
		$end   = strrpos( $rest, "\n" );
		if ( false === $end ) {
			continue;
		}
		foreach ( explode( "\n", substr( $rest, 0, $end ) ) as $line ) {
			if ( ! str_ends_with( $line, ';' ) ) {
				throw new Problem( "The rows of a table can't be read: $shown" );
			}
			check_statement( substr( $line, 0, -1 ), "INSERT INTO $quote (", $shown );
		}
		write( $sql, substr( $rest, 0, $end + 1 ), $to );
		$rest = substr( $rest, $end + 1 );
	}
	if ( '' !== $rest ) {
		throw new Problem( "The rows of a table end in the middle: $shown" );
	}
}

function unpack_file( array $f, string $to, Pieces $pieces ): void {
	$shown = 'The file ' . shown( (string) $f['p'] );
	$h     = @fopen( $to, 'xb' );
	if ( ! $h ) {
		throw new Problem( "$shown could not be made. If two names differ only in capital letters, unpack on Linux." );
	}
	$size = 0;
	foreach ( $f['x'] ?? array() as $piece ) {
		$bytes = $pieces->read( 'file', $piece, $shown );
		$size += strlen( $bytes );
		write( $h, $bytes, $to );
	}
	if ( ! fclose( $h ) || $size !== ( $f['s'] ?? null ) ) {
		throw new Problem( "$shown isn't whole." );
	}
	touch( $to, max( 0, (int) ( $f['m'] ?? 0 ) ) );
	chmod( $to, (int) ( $f['o'] ?? 0600 ) & 0777 );
}

/** The sites in the folder: where, what about.json says. */
function sites( string $folder ): array {
	$out = array();
	foreach ( scandir( $folder ) ?: array() as $dir ) {
		$about = '.' === $dir[0] || ! is_file( "$folder/$dir/about.json" ) ? null : json_decode( (string) file_get_contents( "$folder/$dir/about.json", length: 65536 ), true );
		if ( is_array( $about ) && 'WP Sites HQ' === ( $about['app'] ?? '' ) ) {
			$out[] = array( 'dir' => "$folder/$dir" ) + $about;
		}
	}
	if ( ! $out ) {
		throw new Problem( 'There is no backup of WP Sites HQ in this folder. It is the one with wp-sites-hq-backups.json in it.' );
	}
	return $out;
}

function text( mixed $value ): string {
	return is_scalar( $value ) ? shown( (string) $value ) : '?';
}

/** The files that the lists of a person left out of the backup, and each of their names if asked for. */
function left_out( array $list, bool $names ): void {
	$left = array_filter( (array) ( $list['left'] ?? array() ), 'is_array' );
	if ( ! $left ) {
		return;
	}
	$words = array_merge( (array) ( $list['leave_out']['types'] ?? array() ), (array) ( $list['leave_out']['folders'] ?? array() ) );
	$bytes = array_sum( array_filter( array_column( $left, 's' ), 'is_int' ) );
	say( sprintf( '  %d files with %s MB are not in the backup, because the lists in WP Sites HQ left them out: %s', count( $left ), number_format( $bytes / 1024 ** 2, 1 ), implode( ', ', array_map( 'text', $words ) ) ) );
	if ( ! $names ) {
		say( '  --left-out names each of them' );
		return;
	}
	foreach ( $left as $f ) {
		$at = match ( $f['r'] ?? '' ) {
			'wordpress', 'config' => '',
			'content'             => 'wp-content/',
			default               => 'wp-content/' . text( $f['r'] ?? '' ) . '/',
		};
		say( "  left out: $at" . text( $f['p'] ?? '' ) );
	}
}

function main( array $args ): void {
	$names = in_array( '--left-out', $args, true );
	$args  = array_values( array_diff( $args, array( '--left-out' ) ) );
	$key_file = null;
	$at       = array_search( '--key-file', $args, true );
	if ( false !== $at ) {
		$key_file = $args[ $at + 1 ] ?? throw new Problem( '--key-file needs the name of a file.' );
		array_splice( $args, $at, 2 );
	}
	if ( count( $args ) !== 2 ) {
		throw new Problem( 'Use it like this: php unpack-backup.php <backup folder> <empty target folder> [--key-file <file>] [--left-out]' );
	}
	if ( PHP_VERSION_ID < 80000 || PHP_INT_SIZE < 8 || ! function_exists( 'sodium_crypto_aead_xchacha20poly1305_ietf_decrypt' ) || ! function_exists( 'gzinflate' ) ) {
		throw new Problem( 'This needs PHP 8, 64 bit, with the extensions sodium and zlib. php -m lists what yours has.' );
	}
	[ $folder, $target ] = $args;
	if ( ! is_dir( $folder ) ) {
		throw new Problem( "There is no such folder: $folder" );
	}
	if ( is_link( $target ) || file_exists( $target ) && ( ! is_dir( $target ) || count( scandir( $target ) ?: array() ) !== 2 ) ) {
		throw new Problem( "The target has to be an empty folder, or not there yet: $target" );
	}

	say( 'Sites in this folder:' );
	$sites = sites( $folder );
	$site  = $sites[ choose( 'site', array_map( fn( $s ) => text( $s['site'] ?? '' ) . ', ' . text( $s['url'] ?? '' ), $sites ) ) ];
	if ( 1 !== ( $site['format'] ?? null ) ) {
		throw new Problem( 'This backup was made by a newer WP Sites HQ. Take the unpack-backup.php that belongs to it.' );
	}
	if ( null !== $key_file ) {
		$words = @file_get_contents( $key_file );
		$key   = key_from( false === $words ? throw new Problem( "This file can't be read: $key_file" ) : $words );
	} else {
		$key = key_from( ask( 'The recovery key (13 groups of 4):' ) );
	}
	if ( substr( hash( 'sha256', 'wpshq backup key id' . $key ), 0, 16 ) !== ( $site['key'] ?? '' ) ) {
		throw new Problem( 'This backup was made with another key.' );
	}

	$lists = array();
	foreach ( glob( addcslashes( $site['dir'], '*?[]{}\\' ) . '/backups/*.list' ) ?: array() as $path ) {
		$name = basename( $path, '.list' );
		$json = open_sealed( $key, 'list', $name, (string) file_get_contents( $path ), 4 * 1024 ** 3 - 1 );
		$list = null === $json ? null : json_decode( $json, true );
		unset( $json );
		if ( ! is_array( $list ) || 1 !== ( $list['format'] ?? null ) ) {
			say( "backups/$name.list is damaged. The backup it belongs to can't be unpacked." );
			continue;
		}
		$lists[] = array( $list['started_at'], $path, sprintf( '%s UTC, %d files, %d tables', gmdate( 'Y-m-d H:i', (int) $list['started_at'] ), count( $list['files'] ), count( $list['tables'] ) ) );
		unset( $list );
	}
	if ( ! $lists ) {
		throw new Problem( 'There is no whole backup of this site.' );
	}
	rsort( $lists );
	say( 'Its backups, the newest first:' );
	$path = $lists[ choose( 'backup', array_column( $lists, 2 ) ) ][1];
	$list = json_decode( (string) open_sealed( $key, 'list', basename( $path, '.list' ), (string) file_get_contents( $path ), 4 * 1024 ** 3 - 1 ), true );

	// wp-config.php and all passwords in the database come out of it, so it is for this user until each file has its own rights.
	umask( 0077 );
	if ( ! is_dir( $target ) && ! mkdir( $target ) ) {
		throw new Problem( "This folder could not be made: $target" );
	}
	$target = (string) realpath( $target );
	$pieces = new Pieces( $site['dir'], $key, $list['packs'] );
	make_folder( $target, "$target/files" );
	foreach ( $list['folders'] as $f ) {
		make_folder( $target, place( $target, $f['root'] ?? null, $f['path'] ?? null ) );
	}
	foreach ( $list['files'] as $f ) {
		$to = place( $target, $f['r'] ?? null, $f['p'] ?? null );
		make_folder( $target, dirname( $to ) );
		unpack_file( $f, $to, $pieces );
	}
	$to  = "$target/database.sql";
	$sql = fopen( $to, 'xb' );
	foreach ( $list['database']['session'] ?? array() as $set ) {
		check_statement( (string) $set, 'SET ', 'how it is loaded' );
		write( $sql, "$set;\n", $to );
	}
	$rows = 0;
	foreach ( $list['tables'] as $t ) {
		unpack_table( $sql, $t, $pieces, $to );
		$rows += (int) $t['rows'];
	}
	if ( ! fclose( $sql ) ) {
		throw new Problem( 'The disk may be full: database.sql could not be written.' );
	}
	// Last, and what is in a folder before it: some may not be written into.
	foreach ( $list['folders'] as $f ) {
		chmod( place( $target, $f['root'], $f['path'] ), (int) $f['mode'] & 0777 );
	}

	say();
	say( sprintf( 'Done: %d files, %d tables with %d rows. Every part was checked.', count( $list['files'] ), count( $list['tables'] ), $rows ) );
	foreach ( PLACES as $root => $name ) {
		if ( is_dir( "$target/$name" ) ) {
			$was = text( $list['layout']['folders'][ $root ] ?? '?' );
			say( "  $name/ " . match ( $root ) {
				'wordpress' => 'is the WordPress folder',
				'config'    => 'has the wp-config.php, which was one folder above it',
				default     => "was at $was, seen from there",
			} );
		}
	}
	say( '  database.sql is the database, with tables that begin with ' . text( $list['prefix'] ?? '' ) );
	foreach ( array_slice( $list['missing'] ?? array(), 0, 50 ) as $m ) {
		say( '  not in the backup: ' . text( $m['what'] ?? '' ) . ' ' . text( $m['path'] ?? '' ) . ' (' . text( $m['why'] ?? '' ) . ')' );
	}
	if ( count( $list['missing'] ?? array() ) > 50 ) {
		say( sprintf( '  and %d more that are not in the backup', count( $list['missing'] ) - 50 ) );
	}
	left_out( $list, $names );
}

ini_set( 'memory_limit', '-1' ); // The list of a big site is big.
ini_set( 'pcre.jit', '0' ); // Its stack is too small for a line of some megabytes.
ini_set( 'pcre.backtrack_limit', '1000000000' );
ini_set( 'pcre.recursion_limit', '100000' );
try {
	main( array_slice( $argv, 1 ) );
} catch ( Problem $e ) {
	fwrite( STDERR, "\n" . $e->getMessage() . "\n" );
	if ( isset( $argv[2] ) && is_dir( $argv[2] ) && count( scandir( $argv[2] ) ?: array() ) > 2 && ! str_starts_with( $e->getMessage(), 'The target' ) ) {
		fwrite( STDERR, "What is in {$argv[2]} is not whole. Delete it before you try again.\n" );
	}
	exit( 1 );
}
