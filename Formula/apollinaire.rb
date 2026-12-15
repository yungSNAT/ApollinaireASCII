class Apollinaire < Formula
  desc "Static art, block lettering and animation as real ASCII text"
  homepage "https://yungsnat.github.io/ApollinaireASCII/"
  version "0.7.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.7.0/apollinaire-v0.7.0-aarch64-apple-darwin.tar.gz"
      sha256 "3eff6ece2fa75b257131d050d333b179ae84dba0a9e270304874259825fa6c80"
    end
    on_intel do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.7.0/apollinaire-v0.7.0-x86_64-apple-darwin.tar.gz"
      sha256 "c0d88c31d6cfae5bde7df73cbd277f05d4e3cedf3355e4c18db58c052a4968fc"
    end
  end
  on_linux do
    on_arm do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.7.0/apollinaire-v0.7.0-aarch64-unknown-linux-musl.tar.gz"
      sha256 "a35e2d5b505808580cca313961bcd457408334160866015d6524668e3bc15609"
    end
    on_intel do
      url "https://github.com/yungSNAT/ApollinaireASCII/releases/download/v0.7.0/apollinaire-v0.7.0-x86_64-unknown-linux-musl.tar.gz"
      sha256 "ad42056cb731f05f0a4d3c43bb5d2078dcf7c1815d25c6b2a354c8c8631eed24"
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
