### Fixed

- **Send to device: a download keeps its name** ([#2141](https://github.com/anefzaoui/misterdownloadmanager/issues/2141)):
  an unfinished download sent to another MDM was listed there under what its address says
  (`get.php`, in General), even when you had renamed it. It now arrives under the name it has here,
  in the category and folder that name's type gives, once the MDM that receives it has this version.
