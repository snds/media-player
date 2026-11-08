// WEB-011: the cache-first data layer.
export { CachedReads, scopeKey, type CacheScope, type From } from './reads';
export {
  DB_NAME,
  DEFAULT_LIMITS,
  ENTRY_FORMAT,
  UPGRADES,
  memoryCache,
  noCache,
  openCache,
  type CacheLimits,
  type CacheStore,
  type OpenOptions,
  type Upgrade,
} from './store';
