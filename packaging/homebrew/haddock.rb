class Haddock < Formula
  desc "Generate shell-friendly project launchers for fast directory jumping"
  homepage "https://github.com/brunow/haddock"
  url "https://github.com/brunow/haddock/archive/refs/tags/v0.1.0.tar.gz"
  sha256 "118f124e3f2ac82bc2ac48f82989dcbf4ebd9406975f46cac34f9edb3efb2126"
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

    assert_path_exists testpath/".haddock/bin/App"
    assert_path_exists testpath/".haddock/aliases.sh"
  end
end
