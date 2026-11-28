// Re-export shim: the domain modules below are the single source of truth.
// Consumers keep importing `'$lib/utils/rest'`; migrate to the domain paths over time.
export * from './http/types';
export * from './http/query';
export * from './http/headers';
export * from './http/cookies';
export * from './http/content-type';
export * from './http/multipart';
export * from './http/raw-dump';
export * from './curl/tokenize';
export * from './curl/parse';
export * from './curl/build';
export * from './validation/rules';
