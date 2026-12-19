group "default" {
  targets = ["tablet-android", "desktop-linux", "desktop-windows"]
}

target "tablet-android" {
  context    = "."
  dockerfile = "docker/Dockerfile.tablet-android"
  target     = "export"
  output     = ["type=local,dest=dist-docker/tablet-android"]
}

target "tablet-test" {
  context    = "."
  dockerfile = "docker/Dockerfile.tablet-android"
  target     = "verify"
  output     = ["type=cacheonly"]
}

target "desktop-linux" {
  context    = "."
  dockerfile = "docker/Dockerfile.desktop-linux"
  target     = "export"
  output     = ["type=local,dest=dist-docker/desktop-linux"]
}

target "desktop-windows" {
  context    = "."
  dockerfile = "docker/Dockerfile.desktop-windows"
  target     = "export"
  output     = ["type=local,dest=dist-docker/desktop-windows"]
}
