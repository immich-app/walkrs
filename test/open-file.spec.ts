import { openFile } from '@immich/walkrs';
import { execFileSync } from 'node:child_process';
import { fstatSync, readFileSync } from 'node:fs';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';

describe.runIf(process.platform === 'linux')('openFile', () => {
  let folder: string;
  let root: string;
  let outside: string;

  beforeEach(async () => {
    folder = await fs.mkdtemp(path.join(os.tmpdir(), 'walkrs-open-file-'));
    root = path.join(folder, 'photos');
    outside = path.join(folder, 'photos2');
    await fs.mkdir(path.join(root, 'album'), { recursive: true });
    await fs.mkdir(outside);
    await fs.writeFile(path.join(root, 'album', 'a.jpg'), 'photo');
    await fs.writeFile(path.join(outside, 'a.jpg'), 'secret');
  });

  afterEach(() => fs.rm(folder, { recursive: true, force: true }));

  const read = async (file: string, from = root) => {
    const opened = await openFile({ root: from, path: file });
    try {
      return readFileSync(opened.fd, 'utf8');
    } finally {
      opened.close();
    }
  };

  const swapAlbum = async () => {
    await fs.rename(path.join(root, 'album'), path.join(root, 'moved'));
    await fs.symlink(outside, path.join(root, 'album'));
  };

  it('should open a file', async () => {
    await expect(read(path.join(root, 'album', 'a.jpg'))).resolves.toBe('photo');
  });

  it('should follow a root that is a symlink', async () => {
    const link = path.join(folder, 'link');
    await fs.symlink(root, link);

    await expect(read(path.join(link, 'album', 'a.jpg'), link)).resolves.toBe('photo');
    await expect(read(path.join(link, 'album', 'a.jpg'), `${link}/`)).resolves.toBe('photo');
  });

  it('should follow a relative symlink that stays in the root', async () => {
    await fs.symlink('album/a.jpg', path.join(root, 'b.jpg'));

    await expect(read(path.join(root, 'b.jpg'))).resolves.toBe('photo');
  });

  it('should refuse a file and a folder that are symlinks to the outside', async () => {
    await fs.symlink(path.join(outside, 'a.jpg'), path.join(root, 'file.jpg'));
    await fs.symlink('../photos2', path.join(root, 'folder'));

    await expect(read(path.join(root, 'file.jpg'))).rejects.toMatchObject({ code: 'EXDEV' });
    await expect(read(path.join(root, 'folder', 'a.jpg'))).rejects.toMatchObject({ code: 'EXDEV' });
    await expect(openFile({ root, path: path.join(root, 'folder'), directory: true })).rejects.toMatchObject({
      code: 'EXDEV',
    });
  });

  it('should fail like node:fs', async () => {
    const missing = path.join(root, 'missing.jpg');
    const expected = await fs.open(missing).catch((error: NodeJS.ErrnoException) => error);

    const error = await openFile({ root, path: missing }).catch((error: NodeJS.ErrnoException) => error);

    expect(error).toEqual(expected);
    expect({ ...error }).toEqual({ ...expected });
  });

  it('should refuse paths outside the root', async () => {
    await expect(read(path.join(outside, 'a.jpg'))).rejects.toMatchObject({ code: 'EINVAL' });
    await expect(read(`${root}/../photos2/a.jpg`)).rejects.toMatchObject({ code: 'EXDEV' });
  });

  it('should refuse a folder and a named pipe', async () => {
    const pipe = path.join(root, 'pipe');
    execFileSync('mkfifo', [pipe]);

    await expect(read(path.join(root, 'album'))).rejects.toMatchObject({ code: 'EINVAL' });
    await expect(read(root)).rejects.toMatchObject({ code: 'EINVAL' });
    await expect(read(pipe)).rejects.toMatchObject({ code: 'EINVAL' });
  });

  it('should open a folder that can be used after it was swapped', async () => {
    const opened = await openFile({ root, path: path.join(root, 'album'), directory: true });
    await swapAlbum();

    const entry = `/proc/self/fd/${opened.fd}`;
    await fs.writeFile(`${entry}/b.jpg`, 'new', { flag: 'wx' });
    await fs.unlink(`${entry}/a.jpg`);
    opened.close();

    await expect(fs.readdir(path.join(root, 'moved'))).resolves.toEqual(['b.jpg']);
    await expect(fs.readdir(outside)).resolves.toEqual(['a.jpg']);
  });

  it('should open the root as a folder', async () => {
    const opened = await openFile({ root, path: root, directory: true });

    await expect(fs.readdir(`/proc/self/fd/${opened.fd}`)).resolves.toEqual(['album']);

    opened.close();
  });

  it('should close only once', async () => {
    const opened = await openFile({ root, path: path.join(root, 'album', 'a.jpg') });
    const { fd } = opened;
    opened.close();
    const reused = await openFile({ root, path: path.join(root, 'album', 'a.jpg') });

    opened.close();

    expect(reused.fd).toBe(fd);
    expect(fstatSync(reused.fd).size).toBe(5);
    expect(() => opened.fd).toThrow('The file is closed');
    reused.close();
  });
});
