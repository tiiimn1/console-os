# shellcheck shell=bash
# Copy the built ISO to where the Windows virtual machine reads it from.
# Source after common.sh.

# publish_vm_iso <source iso> <target path>
#
# Copies to a temporary file next to the target and then renames it over the
# target, so the target is never left half written. Windows refuses the rename
# while a running VMware VM holds the old ISO open.
publish_vm_iso() {
	local source="$1" target="$2" tmp error
	tmp="$target.new"

	[ -f "$source" ] || die "no ISO to copy: $source does not exist"
	[ ! -d "$target" ] || die "VM_ISO_PATH must be a file name, but $target is a directory"

	error="$(mkdir -p "$(dirname "$target")" 2>&1)" ||
		die "cannot create the folder for $target: $error"

	echo "Copying the ISO to $target ..."
	if ! error="$(cp -f "$source" "$tmp" 2>&1)"; then
		rm -f "$tmp" 2>/dev/null || true
		die "copying the ISO to $tmp failed: $error"
	fi

	if ! error="$(mv -f "$tmp" "$target" 2>&1)"; then
		rm -f "$tmp" 2>/dev/null || true
		cat >&2 <<EOF

ERROR: could not replace $target
  $error

The file is most likely locked because a VMware virtual machine is running
with this ISO attached. Power off the VM (Power Off, not Suspend), then run:

  scripts/build-local.sh --copy-only

The new ISO is safe in $source; nothing needs to be rebuilt.
EOF
		return 1
	fi
	echo "ISO copied to $target"
}
