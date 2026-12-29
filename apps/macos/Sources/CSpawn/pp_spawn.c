#ifndef _DARWIN_C_SOURCE
#define _DARWIN_C_SOURCE 1
#endif

#include "pp_spawn.h"

#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <spawn.h>
#include <unistd.h>

static void close_pair(int fds[2]) {
    if (fds[0] >= 0) close(fds[0]);
    if (fds[1] >= 0) close(fds[1]);
    fds[0] = -1;
    fds[1] = -1;
}

pid_t pp_spawn(const char *const argv[],
               const char *const envp[],
               const char *cwd,
               int *out_fd,
               int *err_fd) {
    if (argv == NULL || argv[0] == NULL || out_fd == NULL || err_fd == NULL) {
        return -EINVAL;
    }
    *out_fd = -1;
    *err_fd = -1;

    int out_pipe[2] = {-1, -1};
    int err_pipe[2] = {-1, -1};
    if (pipe(out_pipe) != 0) {
        return -errno;
    }
    if (pipe(err_pipe) != 0) {
        int saved = errno;
        close_pair(out_pipe);
        return -saved;
    }

    posix_spawn_file_actions_t actions;
    posix_spawnattr_t attr;
    int rc = posix_spawn_file_actions_init(&actions);
    if (rc != 0) {
        close_pair(out_pipe);
        close_pair(err_pipe);
        return -rc;
    }
    rc = posix_spawnattr_init(&attr);
    if (rc != 0) {
        posix_spawn_file_actions_destroy(&actions);
        close_pair(out_pipe);
        close_pair(err_pipe);
        return -rc;
    }

    rc = posix_spawn_file_actions_addopen(&actions, STDIN_FILENO, "/dev/null", O_RDONLY, 0);
    if (rc == 0) rc = posix_spawn_file_actions_adddup2(&actions, out_pipe[1], STDOUT_FILENO);
    if (rc == 0) rc = posix_spawn_file_actions_adddup2(&actions, err_pipe[1], STDERR_FILENO);
    if (rc == 0) rc = posix_spawn_file_actions_addclose(&actions, out_pipe[0]);
    if (rc == 0) rc = posix_spawn_file_actions_addclose(&actions, err_pipe[0]);
    if (rc == 0) rc = posix_spawn_file_actions_addclose(&actions, out_pipe[1]);
    if (rc == 0) rc = posix_spawn_file_actions_addclose(&actions, err_pipe[1]);
    if (rc == 0 && cwd != NULL && cwd[0] != '\0') {
        rc = posix_spawn_file_actions_addchdir_np(&actions, cwd);
    }
    if (rc == 0) {
        rc = posix_spawnattr_setflags(&attr, POSIX_SPAWN_SETPGROUP);
    }
    if (rc == 0) {
        rc = posix_spawnattr_setpgroup(&attr, 0);
    }
    if (rc != 0) {
        posix_spawnattr_destroy(&attr);
        posix_spawn_file_actions_destroy(&actions);
        close_pair(out_pipe);
        close_pair(err_pipe);
        return -rc;
    }

    pid_t pid = 0;
    rc = posix_spawn(&pid, argv[0], &actions, &attr,
                     (char *const *)argv, (char *const *)envp);
    posix_spawnattr_destroy(&attr);
    posix_spawn_file_actions_destroy(&actions);

    close(out_pipe[1]);
    close(err_pipe[1]);
    if (rc != 0) {
        // posix_spawn returns the error number instead of setting errno.
        close_pair(out_pipe);
        close_pair(err_pipe);
        return -rc;
    }
    *out_fd = out_pipe[0];
    *err_fd = err_pipe[0];
    return pid;
}

int pp_kill_group(pid_t pid, int sig) {
    if (pid <= 0) {
        return -EINVAL;
    }
    if (kill(-pid, sig) != 0) {
        return -errno;
    }
    return 0;
}
