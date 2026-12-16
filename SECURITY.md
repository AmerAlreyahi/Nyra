# Security policy

## Supported versions

Lucidra has not had a release yet. Once releases start, only the latest release receives
security fixes.

## Reporting a vulnerability

Please **do not open a public issue** for a security problem.

Report it privately through GitHub:
[Security → Report a vulnerability](https://github.com/AmerAlreyahi/lucidra/security/advisories/new).

Include what you found, how to reproduce it (a sample file if a malformed file triggers it), and
the affected platform and version. You will get an acknowledgement as soon as the maintainer can,
and a fix or mitigation plan once the report is confirmed.

## Scope

Of particular interest:

- Malformed media files (images, video, audio, subtitles, playlists) that crash Lucidra, hang it,
  or execute code.
- Anything that sends data off the machine without the user's explicit action.
- Credential handling for self-hosted sources (credentials must live only in the OS keyring).
- The extension host: an extension escaping its declared permissions.
- Update verification (minisign-signed checksums).

Vulnerabilities in libmpv/FFmpeg themselves should be reported upstream as well.
