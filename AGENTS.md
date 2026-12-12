# Repository workflow

Commit and push completed changes to the branch's configured upstream unless the user asks to keep them local. Follow the repository's SemVer commit hook. Use local builds and tests for verification.

## Nexus Mods releases

Always upload Sect Forge releases directly through the Nexus Mods API. Skip the GitHub Actions mirror. Use the published GitHub assets for the requested tag and check their digests. Zip the Windows editor and CLI together and upload the Apple Silicon ZIP unchanged. Check existing versions before uploading, then confirm both main files show the requested version on mod 268. Keep the API key out of files, logs and release notes.

## Campaign testing

Skip startup movies and campaign intros on every interactive test launch. Use the local `zzz_sectforge_skip_intros.pack` movie pack, which overrides the relevant `videos_tables` entries. Keep the frontend leader's video references intact because the campaign loader expects them. Leave Spectra profiles alone.
