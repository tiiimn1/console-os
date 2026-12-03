# shellcheck shell=bash
# Prerequisite checks for local (WSL2) builds and tests.
# Source after common.sh.

check_wsl2() {
	local release
	release="$(cat /proc/sys/kernel/osrelease)"
	case "$release" in
	*microsoft*) ;;
	*Microsoft*)
		die "this is WSL1 (kernel $release); the build needs WSL2. In PowerShell run: wsl --set-version <distro> 2"
		;;
	*)
		die "not running inside WSL2 (kernel $release). The local scripts are for WSL2; GitHub Actions builds with scripts/build-iso.sh directly."
		;;
	esac
}

check_host_distro() {
	local codename arch
	codename="$(. /etc/os-release && echo "${VERSION_CODENAME:-unknown}")"
	arch="$(dpkg --print-architecture)"
	[ "$codename" = trixie ] ||
		die "this WSL distribution is '$codename'; use Debian trixie, the same release CI builds in. In PowerShell run: wsl --install -d Debian"
	[ "$arch" = amd64 ] ||
		die "architecture is $arch; the ISO can only be built on amd64 (x86_64)"
}

# check_repo_location <repo root>
check_repo_location() {
	local fstype
	fstype="$(findmnt -no FSTYPE -T "$1")"
	case "$1:$fstype" in
	/mnt/[a-z]/*:* | *:9p | *:drvfs)
		die "the repository is on a Windows drive ($1). Builds there are very slow and break Linux permissions. Clone it into the WSL file system instead, e.g.: git clone <url> ~/console-os"
		;;
	esac
}

# check_free_space <directory> <GiB needed>
check_free_space() {
	local dir="$1" need="$2" free
	# The directory may not exist yet: check its closest existing parent.
	while [ ! -d "$dir" ]; do
		dir="$(dirname "$dir")"
	done
	free="$(df --output=avail -BG "$dir" | tail -n1 | tr -dc '0-9')"
	[ "$free" -ge "$need" ] ||
		die "not enough free disk space for $1: ${free} GiB free, ${need} GiB needed"
}

# The WSL virtual disk grows on a Windows drive (C: by default) and reports a
# much larger size than what is really available there.
check_windows_drive_space() {
	local free
	[ "$(findmnt -no FSTYPE /mnt/c 2>/dev/null)" = 9p ] || return 0
	free="$(df --output=avail -BG /mnt/c | tail -n1 | tr -dc '0-9')"
	if [ "$free" -lt "$1" ]; then
		warn "only ${free} GiB free on the Windows C: drive; the WSL disk may be unable to grow"
	fi
}

# check_packages <package>...
check_packages() {
	local missing
	missing="$(missing_packages "$@" | tr '\n' ' ')"
	[ -z "$missing" ] ||
		die "missing packages. Install them with:
  sudo apt-get update && sudo apt-get install -y --no-install-recommends ${missing% }"
}
