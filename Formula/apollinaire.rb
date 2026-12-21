class Apollinaire < Formula
  desc "Static art, block lettering and animation as real ASCII text"
  homepage "https://yungsnat.github.io/ApollinaireASCII/"
  version "0.10.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.10.0/apollinaire-v0.10.0-aarch64-apple-darwin.tar.gz"
      sha256 "a53ec266d63a8eab00f72c50f192f1e5426569e4254517d2a0d414e360fe867d"
    end
    on_intel do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.10.0/apollinaire-v0.10.0-x86_64-apple-darwin.tar.gz"
      sha256 "5efb419e478f70219829471ba3501e4d5cea4003c21885206012c7e1b3ce8825"
    end
  end
  on_linux do
    on_arm do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.10.0/apollinaire-v0.10.0-aarch64-unknown-linux-musl.tar.gz"
      sha256 "6ff0c8151a88387d8bb03262f62d4b48f38f79c6cb957f36cb8032b9650e3fea"
    end
    on_intel do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.10.0/apollinaire-v0.10.0-x86_64-unknown-linux-musl.tar.gz"
      sha256 "337bc5bcd6131adb2edf8e4f6553d59d3ceff30258c490622542da8b7a7e0d3f"
    end
  end

  def install
    bin.install "apollinaire"
    man1.install "man/apollinaire.1"
    bash_completion.install "completions/apollinaire.bash" => "apollinaire"
    zsh_completion.install "completions/_apollinaire"
    fish_completion.install "completions/apollinaire.fish"
    doc.install "README.md", "THIRD_PARTY_NOTICES.md", "DEPENDENCY_NOTICES.txt", "LICENSES"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/apollinaire --version")
  end
end
