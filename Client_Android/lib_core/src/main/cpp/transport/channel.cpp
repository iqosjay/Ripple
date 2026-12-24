#include "channel.h"

#include <cerrno>

#include <netinet/tcp.h>
#include <sys/epoll.h>
#include <sys/socket.h>
#include <unistd.h>

namespace ripple {

channel::channel(event_looper& looper) : looper_(looper) {}

channel::~channel() {
  if (0 <= socket_) {
    // Closing the sole descriptor also removes the socket from epoll.
    close(socket_);
  }
}

rpc_result channel::connect_to(const sockaddr_in& endpoint, event_looper::deadline until) {
  if (0 <= socket_) {
    return rpc_result::kInvalid;
  }
  socket_ = socket(AF_INET, SOCK_STREAM | SOCK_NONBLOCK | SOCK_CLOEXEC, 0);
  if (0 > socket_) {
    return rpc_result::kIo;
  }
  constexpr int kNoDelay = 1;
  if (0 != setsockopt(socket_, IPPROTO_TCP, TCP_NODELAY, &kNoDelay, sizeof(kNoDelay))) {
    return rpc_result::kIo;
  }
  const int result = connect(socket_, reinterpret_cast<const sockaddr*>(&endpoint), sizeof(endpoint));
  if (0 != result && EINPROGRESS != errno && EINTR != errno) {
    return rpc_result::kIo;
  }
  // TLS can switch direction during a single operation. Subscribe to both edges for the socket lifetime.
  const auto watched = looper_.watch(socket_, EPOLLIN | EPOLLOUT | EPOLLRDHUP);
  if (rpc_result::kOk != watched || 0 == result) {
    return watched;
  }
  const auto status = wait_writable(until);
  if (rpc_result::kOk != status) {
    return status;
  }
  int error = 0;
  socklen_t length = sizeof(error);
  if (0 != getsockopt(socket_, SOL_SOCKET, SO_ERROR, &error, &length) || 0 != error) {
    return rpc_result::kIo;
  }
  return rpc_result::kOk;
}

rpc_result channel::wait_readable(event_looper::deadline until, bool interruptible) {
  return looper_.wait(EPOLLIN, until, interruptible);
}

rpc_result channel::wait_writable(event_looper::deadline until) {
  return looper_.wait(EPOLLOUT, until);
}

int channel::descriptor() const {
  return socket_;
}

}
