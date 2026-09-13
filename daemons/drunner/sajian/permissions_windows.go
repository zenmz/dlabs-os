//go:build windows

package sajian

import "golang.org/x/sys/windows"

// Windows ignores the 0600 mode os.WriteFile is given, so the DACL is set explicitly —
// without this the runner's API token is readable by every local account.
func lockSecretFile(path string) error {
	pengguna, err := windows.GetCurrentProcessToken().GetTokenUser()
	if err != nil {
		return err
	}

	acl, err := windows.ACLFromEntries([]windows.EXPLICIT_ACCESS{{
		AccessPermissions: windows.GENERIC_ALL,
		AccessMode:        windows.GRANT_ACCESS,
		Inheritance:       windows.NO_INHERITANCE,
		Trustee: windows.TRUSTEE{
			TrusteeForm:  windows.TRUSTEE_IS_SID,
			TrusteeType:  windows.TRUSTEE_IS_USER,
			TrusteeValue: windows.TrusteeValueFromSID(pengguna.User.Sid),
		},
	}}, nil)
	if err != nil {
		return err
	}

	// PROTECTED_DACL drops inherited permissions from the parent folder — without it the new
	// DACL only adds, and the inherited Users group can still read.
	return windows.SetNamedSecurityInfo(path, windows.SE_FILE_OBJECT,
		windows.DACL_SECURITY_INFORMATION|windows.PROTECTED_DACL_SECURITY_INFORMATION,
		nil, nil, acl, nil)
}
