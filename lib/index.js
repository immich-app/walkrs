import { getSystemErrorMap } from 'node:util';
import { openFile as nativeOpenFile, walk as nativeWalk, walkOrdered as nativeWalkOrdered } from '../dist/index.js';

export { Matcher } from '../dist/index.js';

export async function* walk(options) {
  for await (const batch of nativeWalk(options)) {
    yield JSON.parse(batch.toString());
  }
}

export function walkOrdered(options) {
  const batches = nativeWalkOrdered(options)[Symbol.asyncIterator]();
  return {
    async next() {
      const { done, value } = await batches.next();
      return done ? { done, value: undefined } : { done, value: JSON.parse(value.toString()) };
    },
    return: (value) => batches.return(value),
    throw: (error) => batches.throw(error),
    [Symbol.asyncIterator]() {
      return this;
    },
  };
}

export async function openFile(options) {
  const result = await nativeOpenFile(options);
  if (typeof result !== 'number') {
    return result;
  }

  const [code, message] = getSystemErrorMap().get(-result) ?? ['UNKNOWN', 'unknown error'];
  const { path } = options;
  throw Object.assign(new Error(`${code}: ${message}, open '${path}'`), {
    errno: -result,
    code,
    syscall: 'open',
    path,
  });
}
