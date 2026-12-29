#ifndef PP_SPAWN_H
#define PP_SPAWN_H

#include <sys/types.h>

#ifdef __cplusplus
extern "C" {
#endif

/// Spawn argv[0] in its own process group (pgid == pid), with stdin = /dev/null,
/// stdout/stderr pipes, the given working directory and an explicit environment
/// (never the parent's environ). No shell is involved.
///
/// Returns the child pid (> 0) on success, or a negative errno on failure.
/// On success *out_fd and *err_fd receive the read ends of the pipes; the caller
/// owns them and must close them.
pid_t pp_spawn(const char *const argv[],
               const char *const envp[],
               const char *cwd,
               int *out_fd,
               int *err_fd);

/// Send a signal to the process group led by pid. Returns 0 on success or a
/// negative errno on failure.
int pp_kill_group(pid_t pid, int sig);

#ifdef __cplusplus
}
#endif

#endif
