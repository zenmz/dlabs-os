//go:build unix

package unit

// The manifest defaults ARE the POSIX form, so nothing is merged here; an unread
// "windows" key simply stays unread.
func mergeOSVariant(b map[string]any) map[string]any { return b }
