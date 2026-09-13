//go:build windows

package unit

// OSVariantKey is the name of the per-OS override block inside a daemon block.
const OSVariantKey = "windows"

// mergeOSVariant overlays the "windows" block onto the daemon fields when running on Windows.
//
// The overlay is SHALLOW and per-field: a field is replaced whole, never merged element by
// element, because a per-index merge of "program" yields an argv nobody wrote in any manifest.
//
// Identity is deliberately not overridable — a slug that differs per OS splits one package
// into two units, and the resulting collision only ever shows up on one platform.
func mergeOSVariant(b map[string]any) map[string]any {
	varian, ok := b[OSVariantKey].(map[string]any)
	if !ok {
		return b
	}

	hasil := make(map[string]any, len(b))
	for k, v := range b {
		hasil[k] = v
	}
	for k, v := range varian {
		if k == "name" || k == "slug" {
			continue
		}
		hasil[k] = v
	}
	return hasil
}
