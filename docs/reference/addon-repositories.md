# Add-on repository reference

A new profile starts with the official repository available from the application
package. Its offers appear in **Settings > Add-ons** on the first offline
start. **Unknown sources** stays off. Choose an offer to review and
install it, then enable the installed add-on separately.

**Settings > Add-ons > Manage sources** controls which official offers appear.
Disabling or removing the source preserves installed packages, settings and data
across restarts. On an existing profile, choose **Use official repository** to
adopt it explicitly. ErsatzRS uses the bundled catalog or the last downloaded
copy if it is newer. If a local repository already owns the same ID, the host
checks its offers before switching. Operator checkout files stay in place.

Operators can also use local Git checkouts and complete repository ZIPs.
**Unknown sources** controls local checkout scans, imports and installation
from these operator-provided sources. Uploading an official-named ZIP uses
the same policy. Installed add-ons continue to run after the setting is turned off.

## Official catalog updates

A new profile checks the public ErsatzRS-addons releases in the background
when due, normally once per day. **Manage sources** shows the catalog version,
its bundled or downloaded origin, and the most recent attempt and success.
Turn automatic checks off to keep the current catalog. A manual check remains
available while the source is enabled and observes the same retry deadline.
Network failures leave the last complete catalog available offline.

The version bundled with ErsatzRS provides an offline starting point.
**Check for updates** in **Settings > Add-ons** refreshes the official catalog.
The **Update available** status filter shows add-ons with eligible updates.
Each **Update** requires a review of the offered version and permissions.
If the offer changes, review the new offer before confirming.

ErsatzRS verifies the size, SHA-256, identity and contents of a downloaded
catalog. At least one package must support the current host and platform.
A package that requires a newer server can appear as incompatible while
other updates remain available. Installation checks each selected package
again. Refreshing the catalog alone leaves installed packages unchanged.

## Repository layout

A repository uses one strict, self-contained layout:

```text
repository.toml
addons/
  org.example.addon.one/
    addon.toml
    ...package files...
  org.example.addon.two/
    addon.toml
    ...package files...
```

Each direct child of `addons/` must be named exactly like the `id` in its
`addon.toml`. Symlinks are refused. A repository scan validates every manifest,
package-local icon, and entrypoint for the current release RID when one is
declared. An add-on without an entrypoint for the current RID remains visible
as unavailable rather than invalidating a cross-platform repository.

## `repository.toml`

The root manifest is strict TOML:

```toml
schema_version = 1
id = "org.example.ersatzrs.addons"
name = "Example add-ons"

[description]
"en-US" = "Example local add-on repository"
```

`schema_version`, `id`, and `name` are required. `id` is a stable lowercase
reverse-DNS identity. `description` is optional; when present it requires a
non-empty `en-US` value. URL, credential, public-key, signature, and package
index fields are not part of this contract.

Validate the root manifest with the host-owned contract validator:

```bash
cargo xtask validate-addon-manifest path/to/repository.toml
```

## Manual Git checkout

Under **Settings > Add-ons > Manage sources**, expand the advanced Git section
to find the checkout directory for the active profile. Clone each repository as
one direct child of that directory using normal operator tooling and
credentials. Then enable **Unknown sources** and choose **Rescan folder**.
ErsatzRS also scans the folder during startup when this setting is enabled.

A failed repository scan records a health warning and preserves the previous
complete offer set. Removing a checkout withdraws its offers and marks its
source missing; already installed immutable snapshots are not deleted. Pulling
new commits changes no running package until the operator refreshes and
explicitly updates that add-on.

## Offline repository bundle

Under **Install from file**, enable **Unknown sources** and confirm the trust
change. Choose one ZIP and select **Review file**. ErsatzRS identifies an
individual package by its root `addon.toml`, or a repository by its root
`repository.toml`. A package review shows the add-on and its requested
permissions. A repository review shows the source identity and offer count.
Confirm to install the individual package or import the repository, or cancel
to discard the upload.

A repository bundle is a ZIP whose root contains the complete layout above.
Uploading it creates or replaces one managed local source and lists its offers;
it does not install every add-on. Replacement is atomic at the persisted source
boundary, and the superseded extracted bundle is removed after a successful
scan.

| Limit | Value |
|---|---:|
| Compressed repository ZIP | 512 MiB |
| Expanded content | 512 MiB |
| Archive entries | 2,048 |
| `repository.toml` | 256 KiB |

Extraction rejects parent traversal, absolute paths, symlinks, special files,
and portable case-colliding paths. A checkout and an offline bundle cannot own
the same repository ID at the same time.

## Installation and updates

Scanning records immutable offer fingerprints but does not execute repository
content. Installing one offer verifies that its files still match the scanned
fingerprint, creates a bounded ZIP internally, extracts it into the managed
package store, and records both archive and content hashes. Runtime invocation
uses only that immutable installed snapshot.

Updates are manual per add-on. ErsatzRS refuses source changes, downgrades, and
same-version replacement. A legacy catalog installation or an installation detached from a removed
local repository can be explicitly adopted at the same version. Adoption
preserves settings and the add-on data namespace.

Installations left behind by the former HTTPS catalog model remain runnable as
**Legacy catalog · unmanaged**. They have no automatic update source and are
reported as such by add-on health until adopted or uninstalled.
