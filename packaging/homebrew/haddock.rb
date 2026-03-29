class Haddock < Formula
  desc "Generate shell-friendly project launchers for fast directory jumping"
  homepage "https://github.com/brunow/haddock"
  url "https://github.com/brunow/haddock/archive/refs/tags/v0.1.0.tar.gz"
  sha256 "REPLACE_WITH_RELEASE_TARBALL_SHA256"
  license "MIT"

  depends_on "rust" => :build

  def install
    system "cargo", "install", *std_cargo_args
  end

  test do
    ENV["HADDOCK_HOME"] = testpath/".haddock"

    projects = testpath/"projects"
    (projects/"App").mkpath
    (testpath/".haddock").mkpath
    (testpath/".haddock/config.toml").write <<~TOML
      watch_dirs = ["#{projects}"]
    TOML

    system bin/"haddock", "generate"

    assert_predicate testpath/".haddock/bin/App", :exist?
    assert_predicate testpath/".haddock/aliases.sh", :exist?
  end
end
