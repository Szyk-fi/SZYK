// Host stand-in for yarns/storage_manager.h (found first through -iquote, see yarns.defines).
// The real one keeps the multi and the calibration in the STM32's flash pages through
// stmlib::Storage, which cannot be compiled or run on a host. This keeps the same interface and the
// same serialisation (it still calls Multi::Serialize / Deserialize / SerializeCalibration) but stores
// the bytes in RAM slots; `yarns_bridge.cc` has the definitions. Nothing else of Yarns is replaced.
#ifndef YARNS_STORAGE_MANAGER_H_
#define YARNS_STORAGE_MANAGER_H_

#include <algorithm>

#include "stmlib/stmlib.h"

#include "stmlib/utils/stream_buffer.h"

namespace yarns {

class StorageManager {
 public:
  StorageManager() { }
  ~StorageManager() { }

  void SaveMulti(uint8_t slot);
  bool LoadMulti(uint8_t slot);
  void SaveCalibration();
  bool LoadCalibration();
  void SysExSendMulti();

  void AppendData(const uint8_t* data, size_t size, bool rewind) {
    if (rewind) {
      stream_buffer_.Rewind();
    }
    stream_buffer_.Write(data, size);
  }

  void DeserializeMulti();

 private:
  stmlib::StreamBuffer<1024> stream_buffer_;
  uint8_t slot_data_[9][1024];
  uint16_t slot_size_[9];

  DISALLOW_COPY_AND_ASSIGN(StorageManager);
};

extern StorageManager storage_manager;

}  // namespace yarns

#endif  // YARNS_STORAGE_MANAGER_H_
