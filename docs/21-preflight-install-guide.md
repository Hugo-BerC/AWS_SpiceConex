# Preflight install guide

Status: written 2026-12-07. Steps and links were read from the official AWS pages listed in section 5 on 2026-12-07. Page text was read, and the link check sent HTTP HEAD requests to the listed URLs, including installer URLs (headers only, no file body downloaded). No installer was downloaded or run, and no step was executed on a real Windows, macOS or Linux machine. Manual checks for the owner: `release/m6-checklist.md`.

SpiceConex needs two tools on the machine: the AWS CLI v2 (minimum 2.9.0) and the Session Manager plugin (minimum 1.2.764.0). The Preflight screen reports their versions and shows one install link per missing or old tool. The app downloads and installs nothing. This guide only collects the official steps. Run the commands yourself, in your own terminal, after reading them.

Minimums: AWS CLI 2.9.0 is the first version with `aws configure export-credentials` (`09-technology-stack.md` section 4). Plugin 1.2.764.0 is the minimum stated by AWS on the install page (section 5).

## 1. Links shown by the app

These are the two links in `crates/core/src/domain/preflight.rs`. Both are the AWS landing pages, and both were checked against the fetched pages in section 5.

| Tool | Link in the app |
|---|---|
| AWS CLI v2 | https://docs.aws.amazon.com/cli/latest/userguide/getting-started-install.html |
| Session Manager plugin | https://docs.aws.amazon.com/systems-manager/latest/userguide/session-manager-working-with-install-plugin.html |

## 2. AWS CLI v2

Source: the AWS CLI install page (section 5). Check the result with `aws --version`. Open a new terminal first so `PATH` is refreshed.

| Platform | Official method | Notes from the page |
|---|---|---|
| Windows | MSI installer `https://awscli.amazonaws.com/AWSCLIV2.msi`, or `msiexec.exe /i https://awscli.amazonaws.com/AWSCLIV2.msi` | 64-bit. All-users install needs admin rights. |
| macOS | Package `https://awscli.amazonaws.com/AWSCLIV2.pkg`, then `sudo installer -pkg AWSCLIV2.pkg -target /`. The page also lists an install script as the recommended method. | The page says macOS 11 and later. |
| Linux | Install script `curl -fsSL https://awscli.amazonaws.com/v2/install.sh \| bash` (current user), or the zip: `awscli-exe-linux-x86_64.zip` or `awscli-exe-linux-aarch64.zip`, then `unzip` and `sudo ./aws/install` | Needs `unzip`, `glibc`, `groff`, `less`. The page lists Amazon Linux, CentOS, Fedora, Ubuntu on x86-64 and ARM. On Amazon Linux, remove the preinstalled yum `awscli` first (`sudo yum remove awscli`). |

The page describes PGP signature checks for the Linux zip and for the install script. Use them if your policy requires verified downloads.

## 3. Session Manager plugin

Source: the plugin install pages (section 5). The plugin needs AWS CLI 1.16.12 or later according to AWS, which the 2.9.0 minimum already covers.

| Platform | Official method |
|---|---|
| Windows | 64-bit Windows 10 or later, or Server 2016 or later. Installer `https://s3.amazonaws.com/session-manager-downloads/plugin/latest/windows/SessionManagerPluginSetup.exe` (a zip variant exists). Needs Administrator rights. Default folder `%PROGRAMFILES%\Amazon\SessionManagerPlugin\bin\`. AWS recommends PowerShell 5 or later or the Command shell. |
| macOS | Signed package: `curl "https://s3.amazonaws.com/session-manager-downloads/plugin/latest/mac/session-manager-plugin.pkg" -o "session-manager-plugin.pkg"` (Apple silicon: `.../mac_arm64/...`), then `sudo installer -pkg session-manager-plugin.pkg -target /` and `sudo ln -s /usr/local/sessionmanagerplugin/bin/session-manager-plugin /usr/local/bin/session-manager-plugin`. A bundled zip installer also exists and needs Python 3.10 or later. |
| Debian, Ubuntu | `.deb` from `.../plugin/latest/ubuntu_64bit/session-manager-plugin.deb` (ARM64: `ubuntu_arm64`), then `sudo dpkg -i session-manager-plugin.deb` |
| Amazon Linux 2, AL2023, RHEL | `sudo yum install -y` (Amazon Linux 2, RHEL 7) or `sudo dnf install -y` (AL2023, RHEL 8 and 9) with `https://s3.amazonaws.com/session-manager-downloads/plugin/latest/linux_64bit/session-manager-plugin.rpm` (ARM64: `linux_arm64`) |

Check the install: `session-manager-plugin --version` must print 1.2.764.0 or later. Running `session-manager-plugin` with no arguments prints "The Session Manager plugin is installed successfully" on success, per AWS.

## 4. If the app still says "not found"

The app looks on `PATH`, or at `aws_cli_path` and `plugin_path` in `settings.toml`. A GUI program may not see the same `PATH` as your terminal. On Windows, AWS says to reopen the terminal or add the install directory to `PATH`. Set the full path in settings if needed. More cases: `20-troubleshooting.md`.

## 5. Sources and fetch date

All fetched 2026-12-07. Page text was read and the URLs were checked with HTTP HEAD requests. No installer was downloaded.

- AWS CLI install: https://docs.aws.amazon.com/cli/latest/userguide/getting-started-install.html
- Plugin install overview, with the minimum version 1.2.764.0: https://docs.aws.amazon.com/systems-manager/latest/userguide/session-manager-working-with-install-plugin.html
- Plugin on Windows: https://docs.aws.amazon.com/systems-manager/latest/userguide/install-plugin-windows.html
- Plugin on macOS: https://docs.aws.amazon.com/systems-manager/latest/userguide/install-plugin-macos-overview.html
- Plugin on Linux: https://docs.aws.amazon.com/systems-manager/latest/userguide/install-plugin-linux-overview.html
- Plugin on Amazon Linux and RHEL: https://docs.aws.amazon.com/systems-manager/latest/userguide/install-plugin-linux.html
- Plugin on Debian and Ubuntu: https://docs.aws.amazon.com/systems-manager/latest/userguide/install-plugin-debian-and-ubuntu.html
- Verify the plugin: https://docs.aws.amazon.com/systems-manager/latest/userguide/install-plugin-verify.html

Not verified: that the commands work on a given machine, that the "latest" download URLs still serve the version you need, and the macOS installer script path for the CLI (the page lists it, this guide does not repeat its commands). AWS can change these pages, so compare with the live page before you act.
