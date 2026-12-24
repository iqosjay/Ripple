#include "event_looper.h"

#include <cerrno>

#include <sys/epoll.h>
#include <sys/eventfd.h>
#include <unistd.h>

namespace ripple {

event_looper::~event_looper() {
  if (0 <= descriptor_epoll_) {
    close(descriptor_epoll_);
  }
  if (0 <= descriptor_wake_) {
    close(descriptor_wake_);
  }
}

bool event_looper::add(int descriptor, std::uint32_t interests) {
  epoll_event registration{};
  registration.events = interests | EPOLLET;
  registration.data.fd = descriptor;
  return 0 == epoll_ctl(descriptor_epoll_, EPOLL_CTL_ADD, descriptor, &registration);
}

rpc_result event_looper::watch(int descriptor, std::uint32_t interests) {
  if (0 <= descriptor_epoll_ || 0 > descriptor) {
    return rpc_result::kInvalid;
  }
  descriptor_epoll_ = epoll_create1(EPOLL_CLOEXEC);
  descriptor_wake_ = eventfd(0, EFD_NONBLOCK | EFD_CLOEXEC);
  if (0 > descriptor_epoll_ || 0 > descriptor_wake_ || !add(descriptor, interests) || !add(descriptor_wake_, EPOLLIN)) {
    return rpc_result::kIo;
  }
  return rpc_result::kOk;
}

void event_looper::wake() const {
  // EAGAIN means the counter already holds a wake. Only interrupted writes need a retry.
  for (;;) {
    if (0 == eventfd_write(descriptor_wake_, 1) || EINTR != errno) {
      return;
    }
  }
}

bool event_looper::take_wake() const {
  eventfd_t value = 0;
  for (;;) {
    if (0 == eventfd_read(descriptor_wake_, &value)) {
      return true;
    }
    if (EINTR != errno) {
      return false;
    }
  }
}

rpc_result event_looper::wait(std::uint32_t interest, deadline until, bool interruptible) {
  for (;;) {
    const auto remaining = std::chrono::ceil<std::chrono::milliseconds>(until - clock::now()).count();
    if (0 >= remaining) {
      return rpc_result::kTimeout;
    }
    epoll_event ready{};
    const auto count = epoll_wait(descriptor_epoll_, &ready, 1, static_cast<int>(remaining));
    if (0 > count && EINTR == errno) {
      continue;
    }
    if (0 > count) {
      return rpc_result::kIo;
    }
    if (0 == count) {
      return rpc_result::kTimeout;
    }
    if (descriptor_wake_ == ready.data.fd) {
      // A noninterruptible exchange may consume the edge but must leave the counter for the idle reader.
      if (interruptible) {
        return rpc_result::kOk;
      }
      continue;
    }
    // Let SO_ERROR or TLS consume the final state, including data coalesced with a close.
    if (0 != (ready.events & (interest | EPOLLERR | EPOLLHUP | EPOLLRDHUP))) {
      return rpc_result::kOk;
    }
  }
}

}
