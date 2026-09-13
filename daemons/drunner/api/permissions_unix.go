//go:build unix

package api

// The 0600 mode os.WriteFile already applied is the whole restriction on POSIX.
func lockSecretFile(string) error { return nil }
