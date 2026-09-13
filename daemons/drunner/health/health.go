// Package health runs a unit's health checks.
//
// WHY IT EXISTS. launchd knows one thing only: whether a process is dead. A daemon that is
// ALIVE but has stopped answering — a deadlock, an exhausted connection pool, a dead
// accepting goroutine — looks exactly like a healthy one. Six manifests in this repo have
// carried a `health` field for a long time, and until now not one line read it.
//
// STATED LIMIT: the checks here prove the endpoint answers, not that the unit is doing its
// job correctly.
package health

import (
	"context"
	"fmt"
	"net"
	"net/http"
	"os/exec"

	"drunnerd/unit"
)

// Probes use single-use connections rather than http.DefaultClient.
//
// The default client keeps idle connections in a pool. After the machine wakes from sleep
// those pooled connections are already dead on the kernel side but Go does not know it yet —
// the next request spends its ENTIRE deadline on a corpse of a connection, and the result is
// "context deadline exceeded" against an endpoint that actually answers in a fraction of a
// millisecond. Proxy is zeroed so a probe to 127.0.0.1 is not subject to whatever HTTP_PROXY
// happens to sit in the runner's environment.
//
// LIMIT: this fix went in on reasoning, not on proof — turning it red would require the
// machine to genuinely sleep, and no script here can do that.
var client = &http.Client{Transport: &http.Transport{DisableKeepAlives: true, Proxy: nil}}

// Check returns nil when the unit is healthy.
func Check(ctx context.Context, s *unit.Health) error {
	if s == nil {
		return nil
	}
	ctx, batal := context.WithTimeout(ctx, s.Tenggat)
	defer batal()

	switch s.Jenis {
	case unit.SehatHTTP:
		req, err := http.NewRequestWithContext(ctx, http.MethodGet, s.URL, nil)
		if err != nil {
			return err
		}
		resp, err := client.Do(req)
		if err != nil {
			return err
		}
		defer resp.Body.Close()
		if resp.StatusCode < 200 || resp.StatusCode >= 400 {
			return fmt.Errorf("status %d", resp.StatusCode)
		}
		return nil

	case unit.SehatTCP:
		var d net.Dialer
		c, err := d.DialContext(ctx, "tcp", s.Alamat)
		if err != nil {
			return err
		}
		return c.Close()

	case unit.SehatUnix:
		var d net.Dialer
		c, err := d.DialContext(ctx, "unix", s.Alamat)
		if err != nil {
			return err
		}
		return c.Close()

	case unit.SehatExec:
		cmd := exec.CommandContext(ctx, s.Perintah[0], s.Perintah[1:]...)
		if out, err := cmd.CombinedOutput(); err != nil {
			return fmt.Errorf("%v: %s", err, summarize(string(out)))
		}
		return nil
	}
	return fmt.Errorf("jenis health %q tak dikenal", s.Jenis)
}

func summarize(s string) string {
	if len(s) > 200 {
		return s[:200] + "…"
	}
	return s
}
