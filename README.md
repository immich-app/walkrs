# @immich/walkrs

High-performance file tree walker for Node.js, built with Rust and the battle-tested [ignore](https://github.com/BurntSushi/ripgrep/tree/master/crates/ignore) crate from ripgrep.

## Background

This project grew out of the need for fast and reliable external library scanning in [Immich](https://github.com/immich-app/immich). Immich needed to scan very large photo libraries efficiently, often containing hundreds of thousands of files across complex directory structures.

By leveraging Rust's performance and the same ignore logic used in ripgrep (one of the fastest file search tools available), walkrs delivers exceptional speed and reliability for file tree traversal.

## Installation

```bash
pnpm add @immich/walkrs
```

## Usage

```typescript
import { walk } from '@immich/walkrs';

// Simple usage - walk a directory
const files: string[] = [];
for await (const batch of walk({ paths: ['/path/to/scan'] })) {
  files.push(...JSON.parse(batch));
}

// Advanced usage with filtering
const photos: string[] = [];
for await (const batch of walk({
  paths: ['/photos', '/backup/photos'],
  extensions: ['.jpg', '.png', '.heic', '.webp'],
  exclusionPatterns: ['**/.stfolder/**'],
  includeHidden: false,
})) {
  photos.push(...JSON.parse(batch));
}
```

### Matching paths without walking

`Matcher` answers whether `walkOrdered` with the same options would return a path, without touching the file system. It assumes the path is a regular file and every folder above it is a real directory.

```typescript
import { Matcher } from '@immich/walkrs';

const matcher = new Matcher({
  paths: ['/photos'],
  exclusionPatterns: ['**/@eaDir/**', '**/Raw'],
  extensions: ['.jpg', '.heic'],
});

matcher.includes('/photos/2020/a.jpg'); // true
matcher.includes('/photos/Raw/a.jpg'); // false: the walk skips the Raw folder
matcher.includesAll(['/photos/.hidden/a.jpg', '/library/a.jpg']); // [false, false]
```

Without `paths`, every folder of the path counts as below the root, so hidden and exclusion rules apply to all of them. Paths that are relative or not normalized (`//`, `.`, `..`, trailing `/`) return `false`.

### Opening files without leaving a folder

`openFile` opens a file for reading, and fails with `EXDEV` if a symlink or `..` in the path leads out of `root`. `root` itself may be a symlink.

```typescript
import { openFile } from '@immich/walkrs';
import { readFileSync } from 'node:fs';

const file = await openFile({ root: '/photos', path: '/photos/2020/a.jpg' });
try {
  readFileSync(file.fd);
} finally {
  file.close();
}
```

- Close the file with `close()`, not with `node:fs`.
- Anything that is not a regular file fails with `EINVAL`, and so does a path that does not start with `root`.
- `directory: true` opens a folder instead. On Linux, `/proc/self/fd/<fd>/<name>` then refers to an entry of that folder even if its path is swapped for a symlink, which makes it safe to delete, create or rename the entry.
- Symlinks are only refused on Linux 5.6 or newer. Other systems, and containers that block `openat2`, open the path as usual.

### Exclusion patterns

- `*` and `?` stay within one path segment; `**` crosses segments.
- Matching ignores case, for non-ASCII letters too (`**/ΚΎΠΡΟΣ/**` matches `Κύπρος`), following JavaScript's `/i` rules: `İ` does not match `i`.
- `{a,b}` lists, `{1..12}` and `{a..e}` ranges (at most 1,000 items per pattern; zero padded ranges such as `{01..03}` are literal), `[abc]`, `[!a]` and `\` escapes.
- A pattern ending in `/**` also excludes the folder or file it names.
- A folder the patterns match is not entered, so nothing below it is returned.
- Negation and extglobs are not supported: `!`, `(`, `)` and `|` are literal, so `**/*(1).jpg` matches `IMG(1).jpg`.

### Inclusion patterns

`inclusionPatterns` limits `walk`, `walkOrdered` and `Matcher` to the files that match at least one of them. Without inclusion patterns, or with an empty list, nothing is limited. They use the same syntax as exclusion patterns, and exclusion patterns still apply: a file that matches both is excluded.

```typescript
walkOrdered({
  paths: ['/photos'],
  inclusionPatterns: ['/photos/*/export_jpeg/**'],
  exclusionPatterns: ['**/@eaDir/**'],
});
```

- A folder no inclusion pattern can match below is not entered: here, `/photos/2020/RAW`. A pattern that can match at any depth, such as `**/export_jpeg/**`, leaves every folder to be read, so anchor inclusion patterns to a path where you can.
- Unlike an exclusion pattern, an inclusion pattern ending in `/**` does not match the folder or file it names.

## Performance

walkrs is designed to handle massive directory trees efficiently. It is greatly affected by multithreading: In benchmarks we have scanned 11M files in under 30 seconds over NFS on a machine with 32 CPU threads available. When restricting walkrs to a single thread, the time for the same task goes up to 208 seconds. Compare this with the single-threaded fast-glob based on nodejs which uses 360 seconds for the same task.

## Benchmarking

Since performance is critical, we provide dedicated benchmark scripts.

### Setup

Before running benchmarks, you need to create benchmark datasets. This is a one-time setup that generates test directories with various file counts. **Note: This can take several minutes to complete depending on your system.**

```bash
pnpm run bench:setup
```

This creates datasets in the `bench/datasets/` directory:

- `10` - 10 files
- `100` - 100 files
- `1k` - 1,000 files
- `10k` - 10,000 files
- `100k` - 100,000 files
- `1m` - 1,000,000 files
- `10m` - 10,000,000 files

### Running Benchmarks

Run benchmarks against any dataset:

```bash
# Run with default settings on all datasets
pnpm run ts:bench

# Run on a specific dataset
pnpm run ts:bench 1m

# Run multiple datasets
pnpm run ts:bench 100 10k 1m
```
